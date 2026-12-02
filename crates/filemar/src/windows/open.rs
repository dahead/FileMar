//! Opening windows: restored ones with their geometry, new ones near the window they come from (cascaded) or at a
//! screen position (tabs dropped outside every window), and the most recently closed window again. Every window
//! draws its own title bar (client-side decorations) so the tabs can live in it.

use crate::app::Root;
use crate::app_state::session_store::SessionStore;
use crate::window_list::{TabBundle, TabHere, Windows};
use filemar_core::session::WindowId;
use filemar_core::session::{WindowGeometry, WindowSession};
use gpui::{
    App, AppContext as _, Bounds, Pixels, Point, TitlebarOptions, WindowBounds, WindowDecorations, WindowHandle,
    WindowOptions, point, px, size,
};

/// New windows opened from a window are placed this far below and right of it.
const CASCADE: f32 = 32.0;
const MIN_WIDTH: f32 = 480.0;
const MIN_HEIGHT: f32 = 320.0;

/// Opens a window with the tabs of `session` and what only this process has of them (`here`: the moving tabs'
/// compare views and parked shells, one entry per tab; empty for a window read from a file).
pub(crate) fn open_window(session: WindowSession, here: Vec<TabHere>, cx: &mut App) -> Option<WindowHandle<Root>> {
    let font = Windows::get(cx).font.clone();
    let options = WindowOptions {
        window_bounds: Some(window_bounds(&session.geometry, cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(filemar_core::APP_NAME.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        app_owns_titlebar_drag: true,
        app_id: Some(filemar_core::APP_NAME.to_owned()),
        window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| cx.new(|cx| Root::new(session, here, font, window, cx)));
    match opened {
        Ok(handle) => {
            crate::window_list::schedule_save(cx);
            Some(handle)
        }
        Err(e) => {
            filemar_ui_base::notice::error(filemar_i18n::tf!("window.cannot_open_window", e));
            None
        }
    }
}

/// The saved geometry as GPUI bounds; without a position the window is centered.
fn window_bounds(g: &WindowGeometry, cx: &App) -> WindowBounds {
    let size = size(px((g.width as f32).max(MIN_WIDTH)), px((g.height as f32).max(MIN_HEIGHT)));
    let bounds = match (g.x, g.y) {
        (Some(x), Some(y)) => Bounds { origin: point(px(x as f32), px(y as f32)), size },
        _ => Bounds::centered(None, size, cx),
    };
    if g.maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) }
}

/// Opens a window with `bundle`'s tabs, sized like window `near` and placed below-right of it, or at screen
/// position `at`.
pub(crate) fn open_bundle(mut bundle: TabBundle, near: Option<&WindowId>, at: Option<Point<Pixels>>, cx: &mut App) {
    let windows = Windows::get(cx);
    let near = near.and_then(|id| windows.list.iter().find(|w| &w.id == id).map(|w| w.bounds));
    // The compare views' results stay held until the new window's tabs have taken them.
    let results = std::mem::take(&mut bundle.results);
    let here = std::mem::take(&mut bundle.here);
    open_window(near_session(bundle, near, at, windows.positions_known), here, cx);
    drop(results);
}

/// A new window's session with `bundle`'s tabs, sized like a window with bounds `near` and placed below-right of
/// it (when `positions_known`), or at screen position `at`.
pub(crate) fn near_session(
    bundle: TabBundle,
    near: Option<Bounds<Pixels>>,
    at: Option<Point<Pixels>>,
    positions_known: bool,
) -> WindowSession {
    let mut geometry = WindowGeometry::default();
    if let Some(b) = near {
        geometry.width = f32::from(b.size.width) as u32;
        geometry.height = f32::from(b.size.height) as u32;
        if positions_known {
            geometry.x = Some((f32::from(b.origin.x) + CASCADE) as i32);
            geometry.y = Some((f32::from(b.origin.y) + CASCADE) as i32);
        }
    }
    if let Some(at) = at {
        geometry.x = Some(f32::from(at.x) as i32);
        geometry.y = Some(f32::from(at.y) as i32);
    }
    WindowSession {
        tabs: bundle.tabs,
        groups: bundle.groups,
        active_tab: bundle.active,
        geometry,
        ..Default::default()
    }
}

/// Opens the most recently closed window again.
pub(crate) fn reopen_closed(cx: &mut App) {
    let session = SessionStore::change(cx, |s| s.closed_windows.pop());
    if let Some(mut session) = session {
        session.closed_at = None;
        open_window(session, Vec::new(), cx);
    }
}

/// Gives `bundle` to window `target` (dropped at its x `x`, or added at the end) and brings it to the front.
pub(crate) fn give_tabs(target: WindowHandle<Root>, bundle: TabBundle, x: Option<f32>, cx: &mut App) {
    cx.defer(move |cx| {
        let _ = target.update(cx, |root, window, cx| root.receive_tabs(bundle, x, window, cx));
        activate(target, cx);
        crate::window_list::schedule_save(cx);
    });
}

/// Brings window `handle` to the front. From a task of its own: on Wayland, activating while the backend is in the
/// middle of handling its events (a window just opened, a deferred update) panics in GPUI ("already borrowed").
pub(crate) fn activate(handle: WindowHandle<Root>, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.update(|cx| {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        });
    })
    .detach();
}
