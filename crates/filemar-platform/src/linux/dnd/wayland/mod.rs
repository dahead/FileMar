//! Wayland drag & drop on winit's connection.
//!
//! winit creates no `wl_data_device`, so this module does: it wraps winit's `wl_display` in a second
//! `wayland-client` backend (`Backend::from_foreign_display`, system libwayland like winit), binds its own
//! `wl_seat`, `wl_pointer` and `wl_data_device` on its own event queue and dispatches that queue on a thread of
//! its own (libwayland's `prepare_read` protocol lets it read the socket alongside winit). All filemar windows of
//! a connection share one dispatcher and data device; events are routed to the window by surface. The last
//! detached window ends the thread, so handles must be dropped before winit's event loop (and its display) goes.

mod globals;
mod source;
mod state;
mod target;

use crate::dnd::{DndCallback, DndWindow, DropEffect, DropEffects};
use state::{Shared, Win, lock};
use std::io;
use std::os::raw::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use wayland_client::Proxy;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_surface::WlSurface;

/// MIME type of tab drags between filemar windows; it names the source process (the data is only a marker: the
/// target takes the tabs from that process).
pub fn tab_mime() -> &'static str {
    static MIME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    MIME.get_or_init(|| format!("{TAB_MIME_PREFIX}{}", std::process::id()))
}

pub const TAB_MIME_PREFIX: &str = "application/x-filemar-tabs;pid=";

/// The connections with attached windows (one per `wl_display`, in practice one).
static CONNECTIONS: Mutex<Vec<Arc<Shared>>> = Mutex::new(Vec::new());

/// Attaches the window with `surface` on `display` (both winit's, from `raw-window-handle`).
pub fn attach(display: *mut c_void, surface: *mut c_void, events: DndCallback) -> Option<Box<dyn DndWindow>> {
    let mut conns = lock(&CONNECTIONS);
    let existing = conns.iter().find(|c| c.display == display as usize).cloned();
    let shared = match existing {
        Some(shared) => shared,
        // SAFETY: `display` is winit's live wl_display; the app drops every DndWindow (ending the dispatcher)
        // before winit's event loop disconnects it, as `Platform::attach_dnd` documents for all windows.
        None => unsafe { Shared::connect(display) }?,
    };
    // SAFETY: `surface` is the live wl_surface of the window being attached; winit keeps it alive as long as the
    // window, which outlives the returned handle. wayland-backend tracks its liveness from here on.
    let surface = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.cast()) }
        .ok()
        .and_then(|id| WlSurface::from_id(&shared.conn, id).ok());
    let Some(surface) = surface else {
        if lock(&shared.inner).windows.is_empty() {
            conns.retain(|c| !Arc::ptr_eq(c, &shared));
            shared.shutdown();
        }
        return None;
    };
    let key = {
        let mut g = lock(&shared.inner);
        g.next_key += 1;
        let key = g.next_key;
        g.windows.push(Win { key, surface, events, effect: DropEffect::None });
        key
    };
    if !conns.iter().any(|c| Arc::ptr_eq(c, &shared)) {
        conns.push(shared.clone());
    }
    Some(Box::new(WaylandDnd { shared, key }))
}

/// The drag & drop connection of one window.
struct WaylandDnd {
    shared: Arc<Shared>,
    key: u64,
}

impl DndWindow for WaylandDnd {
    fn set_drop_effect(&self, effect: DropEffect) {
        let mut g = lock(&self.shared.inner);
        let Some(win) = g.windows.iter_mut().find(|w| w.key == self.key) else { return };
        if win.effect == effect {
            return;
        }
        win.effect = effect;
        let version = g.version();
        let Some(offer) = g.offer.as_mut().filter(|o| o.key == self.key) else { return };
        offer.apply(effect, version);
        drop(g);
        self.shared.flush();
    }

    fn start_drag(&self, paths: &[PathBuf], allowed: DropEffects) -> io::Result<()> {
        source::start_drag(&self.shared, self.key, paths, allowed)
    }

    fn start_tab_drag(&self) -> io::Result<()> {
        source::start_tab_drag(&self.shared, self.key)
    }
}

impl Drop for WaylandDnd {
    fn drop(&mut self) {
        let mut conns = lock(&CONNECTIONS);
        let mut g = lock(&self.shared.inner);
        g.windows.retain(|w| w.key != self.key);
        if let Some(offer) = g.offer.take_if(|o| o.key == self.key) {
            offer.offer.destroy();
        }
        g.finishing.retain(|o| {
            let keep = o.key != self.key;
            if !keep {
                o.offer.destroy();
            }
            keep
        });
        if let Some(drag) = g.drag.take_if(|d| d.key == self.key) {
            drag.source.destroy();
        }
        let last = g.windows.is_empty();
        drop(g);
        if last {
            conns.retain(|c| !Arc::ptr_eq(c, &self.shared));
            drop(conns);
            self.shared.shutdown();
        } else {
            self.shared.flush();
        }
    }
}
