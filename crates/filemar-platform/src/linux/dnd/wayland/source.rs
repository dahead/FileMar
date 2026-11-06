//! Drag source: dragging files out of a window with a `wl_data_source`. Data requests are answered on short-lived
//! threads, so a slow drop target never blocks the dispatcher.

use super::super::reader;
use super::state::{Dispatcher, Emit, Shared, emit, lock};
use super::target::to_effect;
use crate::dnd::{DndEvent, DropEffect, DropEffects};
use crate::linux::clipboard;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

/// The data a source offers: (MIME type, bytes).
pub struct SourceData {
    formats: Arc<Vec<(&'static str, Vec<u8>)>>,
}

/// The running drag.
pub struct Drag {
    pub source: WlDataSource,
    pub key: u64,
    /// The action the target and compositor agreed on so far.
    action: DropEffect,
}

fn to_actions(allowed: DropEffects) -> DndAction {
    let mut actions = DndAction::empty();
    if allowed.copy {
        actions |= DndAction::Copy;
    }
    if allowed.move_ {
        actions |= DndAction::Move;
    }
    actions
}

/// Starts dragging `paths` from window `key`; needs a held primary button press on that window.
pub fn start_drag(shared: &Shared, key: u64, paths: &[PathBuf], allowed: DropEffects) -> io::Result<()> {
    let actions = to_actions(allowed);
    if paths.is_empty() || actions.is_empty() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    start(shared, key, clipboard::encode(paths, false), actions)
}

/// Starts dragging tabs out of window `key` (see `DndWindow::start_tab_drag`); the data is only a marker.
pub fn start_tab_drag(shared: &Shared, key: u64) -> io::Result<()> {
    start(shared, key, vec![(super::tab_mime(), Vec::new())], DndAction::Move)
}

fn start(shared: &Shared, key: u64, formats: Vec<(&'static str, Vec<u8>)>, actions: DndAction) -> io::Result<()> {
    let mut g = lock(&shared.inner);
    if g.version() < 3 {
        // Without `dnd_finished` the end of a drag cannot be told; such compositors are rare.
        return Err(io::ErrorKind::Unsupported.into());
    }
    let (Some(manager), Some(device)) = (&g.manager, &g.device) else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    let win = g.window(key).ok_or(io::ErrorKind::NotFound)?;
    let serial = match &g.press {
        Some((surface, serial)) if *surface == win.surface.id() => *serial,
        _ => return Err(io::Error::other("no primary button press on the window")),
    };
    let formats = Arc::new(formats);
    let source = manager.create_data_source(&shared.qh, SourceData { formats: formats.clone() });
    for (mime, _) in formats.iter() {
        source.offer((*mime).to_owned());
    }
    source.set_actions(actions);
    device.start_drag(Some(&source), &win.surface, None, serial);
    g.press = None;
    // One drag at a time: a previous one whose end never arrived is over now.
    let old = g.drag.replace(Drag { source, key, action: DropEffect::None });
    let e = old.and_then(|old| {
        old.source.destroy();
        g.emit(old.key, DndEvent::DragEnded(DropEffect::None))
    });
    drop(g);
    let flushed = shared.conn.flush().map_err(io::Error::other);
    emit(e);
    flushed
}

impl Dispatch<WlDataSource, SourceData> for Dispatcher {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        data: &SourceData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                let Some(i) = data.formats.iter().position(|(m, _)| *m == mime_type) else { return };
                let formats = data.formats.clone();
                // A failed spawn drops the fd: the target reads an empty answer.
                let _ = thread::Builder::new()
                    .name("filemar-dnd-send".into())
                    .spawn(move || reader::write_all(fd, &formats[i].1));
            }
            wl_data_source::Event::Action { dnd_action } => {
                let mut g = lock(&state.shared.inner);
                if let Some(drag) = g.drag.as_mut().filter(|d| d.source == *source) {
                    drag.action = to_effect(dnd_action);
                }
            }
            wl_data_source::Event::DndFinished => emit(end(&state.shared, source, true)),
            wl_data_source::Event::Cancelled => emit(end(&state.shared, source, false)),
            _ => {}
        }
    }
}

/// The drag of `source` ended: `finished` with the agreed action, otherwise cancelled/refused.
fn end(shared: &Shared, source: &WlDataSource, finished: bool) -> Emit {
    let mut g = lock(&shared.inner);
    source.destroy();
    let drag = g.drag.take_if(|d| d.source == *source)?;
    let effect = if finished { drag.action } else { DropEffect::None };
    g.emit(drag.key, DndEvent::DragEnded(effect))
}
