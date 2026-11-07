//! Drop target: `wl_data_device` enter/motion/leave/drop and the `wl_data_offer`s they bring. The file list is
//! read on a helper thread right at `enter`, so the app can judge the drop while hovering; the dispatcher thread
//! never waits for the drag source.

use super::super::reader;
use super::state::{Dispatcher, Emit, Inner, Shared, emit, lock};
use crate::dnd::{DndEvent, DropEffect, DropPos};
use crate::linux::clipboard::{self, GNOME_FILES, URI_LIST};
use std::io;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, event_created_child};

/// What an offer announced before and during the drag.
#[derive(Default)]
pub struct OfferData(Mutex<OfferInfo>);

#[derive(Default)]
struct OfferInfo {
    mimes: Vec<String>,
    /// The action source and compositor agreed on (last `action` event).
    action: DropEffect,
}

/// A drag over (or dropped on) one of our windows.
pub struct Offer {
    pub offer: WlDataOffer,
    pub key: u64,
    serial: u32,
    pos: DropPos,
    /// The file list format we accept (or the tab marker); `None` for drags without files (always refused, never
    /// reported).
    mime: Option<String>,
    /// Tabs dragged from a filemar window (`super::tab_mime`), not files.
    tabs: bool,
    /// The other filemar process the tabs come from (`None`: this one).
    tab_source: Option<u32>,
    /// The file list; empty until read (`known`).
    paths: Arc<[PathBuf]>,
    known: bool,
    /// The effect last sent to the compositor.
    applied: Option<DropEffect>,
}

/// The single action a source/compositor reports as a drop effect.
pub fn to_effect(action: WEnum<DndAction>) -> DropEffect {
    match action {
        WEnum::Value(a) if a.contains(DndAction::Move) => DropEffect::Move,
        WEnum::Value(a) if a.contains(DndAction::Copy) => DropEffect::Copy,
        _ => DropEffect::None,
    }
}

impl Offer {
    /// The effect the app chose, unless the drag carries no files; tabs always move.
    fn effective(&self, effect: DropEffect) -> DropEffect {
        if self.tabs {
            return DropEffect::Move;
        }
        let refused = self.mime.is_none() || (self.known && self.paths.is_empty());
        if refused { DropEffect::None } else { effect }
    }

    /// Reported to the app (file drags without a readable list are not).
    fn reported(&self) -> bool {
        self.tabs || (self.mime.is_some() && !(self.known && self.paths.is_empty()))
    }

    /// Answers the source with `effect` (accepted MIME type and actions) if it changed. The caller flushes.
    pub fn apply(&mut self, effect: DropEffect, version: u32) {
        let effect = self.effective(effect);
        if self.applied == Some(effect) {
            return;
        }
        self.applied = Some(effect);
        let preferred = match effect {
            DropEffect::Copy => DndAction::Copy,
            DropEffect::Move => DndAction::Move,
            DropEffect::None | DropEffect::Link => DndAction::empty(),
        };
        let accepted = !preferred.is_empty();
        self.offer.accept(self.serial, self.mime.clone().filter(|_| accepted));
        if version >= 3 {
            let actions = if accepted { DndAction::Copy | DndAction::Move } else { DndAction::empty() };
            self.offer.set_actions(actions, preferred);
        }
    }

    fn over(&self) -> DndEvent {
        if self.tabs {
            return DndEvent::TabsOver { pos: self.pos, from: self.tab_source };
        }
        DndEvent::Over { pos: self.pos, paths: self.paths.clone(), keys: None }
    }
}

impl Dispatch<WlDataOffer, OfferData> for Dispatcher {
    fn event(
        _: &mut Self,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        data: &OfferData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut info = lock(&data.0);
        match event {
            wl_data_offer::Event::Offer { mime_type } => info.mimes.push(mime_type),
            wl_data_offer::Event::Action { dnd_action } => info.action = to_effect(dnd_action),
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Dispatcher {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let shared = &state.shared;
        let e = match event {
            wl_data_device::Event::Enter { serial, surface, x, y, id } => enter(shared, serial, &surface, x, y, id),
            wl_data_device::Event::Motion { x, y, .. } => motion(&mut lock(&shared.inner), x, y),
            wl_data_device::Event::Leave => leave(&mut lock(&shared.inner)),
            wl_data_device::Event::Drop => dropped(&mut lock(&shared.inner)),
            // Clipboard offers are not ours to handle (the clipboard module has its own connection).
            wl_data_device::Event::Selection { id: Some(offer) } => {
                offer.destroy();
                None
            }
            _ => None,
        };
        emit(e);
    }

    event_created_child!(Dispatcher, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, OfferData::default()),
    ]);
}

fn pos(x: f64, y: f64) -> DropPos {
    DropPos { x: x as f32, y: y as f32, physical: false }
}

fn enter(shared: &Arc<Shared>, serial: u32, surface: &WlSurface, x: f64, y: f64, id: Option<WlDataOffer>) -> Emit {
    let mut g = lock(&shared.inner);
    if let Some(old) = g.offer.take() {
        old.offer.destroy();
    }
    let offer = id?;
    let Some(win) = g.window_at(&surface.id()) else {
        offer.destroy();
        return None;
    };
    let (key, effect) = (win.key, win.effect);
    let mimes = offer.data::<OfferData>().map(|d| lock(&d.0).mimes.clone()).unwrap_or_default();
    let tab_mime = mimes.iter().find(|m| m.starts_with(super::TAB_MIME_PREFIX)).cloned();
    let tabs = tab_mime.is_some();
    let tab_source = tab_mime
        .as_deref()
        .and_then(|m| m[super::TAB_MIME_PREFIX.len()..].parse::<u32>().ok())
        .filter(|pid| *pid != std::process::id());
    let mime = tab_mime
        .or_else(|| [URI_LIST, GNOME_FILES].into_iter().find(|m| mimes.iter().any(|o| o == m)).map(str::to_owned));
    let has_mime = mime.is_some();
    let mut current = Offer {
        offer: offer.clone(),
        key,
        serial,
        pos: pos(x, y),
        mime,
        tab_source,
        tabs,
        paths: Arc::from(Vec::new()),
        known: tabs,
        applied: None,
    };
    if has_mime && !tabs && !spawn_reader(shared.clone(), offer, mimes) {
        current.known = true; // no thread: an empty, known list refuses the drag
    }
    current.apply(effect, g.version());
    let e = (tabs || (has_mime && !current.known)).then(|| current.over());
    g.offer = Some(current);
    e.and_then(|e| g.emit(key, e))
}

fn motion(g: &mut Inner, x: f64, y: f64) -> Emit {
    let offer = g.offer.as_mut().filter(|o| o.reported())?;
    offer.pos = pos(x, y);
    let (key, e) = (offer.key, offer.over());
    g.emit(key, e)
}

fn leave(g: &mut Inner) -> Emit {
    let offer = g.offer.take()?;
    offer.offer.destroy();
    offer.reported().then(|| g.emit(offer.key, DndEvent::Leave)).flatten()
}

fn dropped(g: &mut Inner) -> Emit {
    let offer = g.offer.take()?;
    if offer.mime.is_none() {
        offer.offer.destroy();
        return None;
    }
    if offer.tabs {
        if g.version() >= 3 {
            offer.offer.finish();
        }
        offer.offer.destroy();
        return g.emit(offer.key, DndEvent::TabsDrop { pos: offer.pos, from: offer.tab_source });
    }
    if offer.known {
        return finish_drop(g, offer);
    }
    g.finishing.push(offer);
    None
}

/// Completes a drop whose file list is known: reports it (or refuses an empty one) and releases the offer.
fn finish_drop(g: &Inner, offer: Offer) -> Emit {
    let version = g.version();
    let accepted = matches!(offer.applied, Some(DropEffect::Copy | DropEffect::Move));
    if offer.paths.is_empty() || !accepted {
        offer.offer.destroy();
        return g.emit(offer.key, DndEvent::Leave);
    }
    let action = offer.offer.data::<OfferData>().map_or(DropEffect::None, |d| lock(&d.0).action);
    let effect = matches!(action, DropEffect::Copy | DropEffect::Move).then_some(action);
    if version >= 3 && effect.is_some() {
        offer.offer.finish();
    }
    offer.offer.destroy();
    g.emit(offer.key, DndEvent::Drop { pos: offer.pos, paths: offer.paths, effect })
}

/// The file list of `offer` arrived: update the hovered offer or complete a pending drop.
fn paths_ready(g: &mut Inner, id: &ObjectId, paths: Arc<[PathBuf]>) -> Emit {
    let version = g.version();
    let effect = g.offer.as_ref().and_then(|o| g.window(o.key)).map_or(DropEffect::None, |w| w.effect);
    if let Some(offer) = g.offer.as_mut().filter(|o| o.offer.id() == *id) {
        offer.paths = paths;
        offer.known = true;
        offer.apply(effect, version);
        let key = offer.key;
        let e = if offer.paths.is_empty() { DndEvent::Leave } else { offer.over() };
        return g.emit(key, e);
    }
    let i = g.finishing.iter().position(|o| o.offer.id() == *id)?;
    let mut offer = g.finishing.swap_remove(i);
    offer.paths = paths;
    offer.known = true;
    finish_drop(g, offer)
}

/// Reads the file list of `offer` on a helper thread; `false` if no thread could be started.
fn spawn_reader(shared: Arc<Shared>, offer: WlDataOffer, mimes: Vec<String>) -> bool {
    let run = move || {
        let files = clipboard::decode(&mimes, &mut |mime| receive(&shared, &offer, mime));
        let paths: Arc<[PathBuf]> = files.map_or_else(|| Arc::from(Vec::new()), |f| f.paths.into());
        let e = paths_ready(&mut lock(&shared.inner), &offer.id(), paths);
        shared.flush();
        emit(e);
    };
    thread::Builder::new().name("filemar-dnd-read".into()).spawn(run).is_ok()
}

/// Asks the source for `mime` and reads the answer (`None` once the offer is gone: the pipe just closes).
fn receive(shared: &Shared, offer: &WlDataOffer, mime: &str) -> Option<Vec<u8>> {
    let (rx, tx) = io::pipe().ok()?;
    offer.receive(mime.to_owned(), tx.as_fd());
    drop(tx); // libwayland sent a duplicate; ours must close or the read never ends
    shared.flush();
    reader::read_all(rx)
}
