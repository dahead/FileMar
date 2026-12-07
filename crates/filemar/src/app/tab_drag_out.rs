//! Tab drags between windows where filemar cannot tell window positions (Wayland). There a window sees the pointer
//! only while it is over it, so a tab drag that leaves its window is handed to the system like a file drag: the
//! tabs get a GPUI drag with an external payload, a path that names them ([`Carried`]: process, window, tab ids –
//! no such file exists). A filemar window the drag passes shows the gap where the tabs would land; a drop there asks
//! the tabs' window (in this process, or another filemar process through the peers) to give them, at the drop's
//! x. When the system ends the drag and no window took the tabs, they open in a new window, like a drop next to all
//! windows. Elsewhere (Windows, X11) the window follows the drag itself and finds the target by its position.

use super::Root;
use super::part::{OwnTabs, WinCx, WindowRequest};
use super::window_ops::TabMoves;
use super::workspace;
use crate::tabs::TabId;
use crate::tabs::Tabs;
use crate::tabs::bar::Incoming;
use crate::tabs::drag::DragEnd;
use crate::window_list::Windows;
use crate::window_ref::WindowRef;
use filemar_core::session::WindowId;
use filemar_fs::ids::Pid;
use gpui::{
    App, AppContext as _, Context, DispatchPhase, DragMoveEvent, ExternalDragPayload, ExternalPaths, FileDragPaths,
    FileDropEvent, IntoElement, Render, StatefulInteractiveElement, Styled as _, WeakEntity, Window, canvas,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Start of the file name that carries tabs.
const MARKER: &str = "filemar-tabs.";

/// How long a window waits, after the system ended its tab drag, for a filemar window to take the tabs before they
/// open in a new window (another process asks through its peer worker).
const TAKEN_WAIT: Duration = Duration::from_millis(300);

/// The value of a tab or chip's GPUI drag: the window the tabs come from.
pub(super) struct TabDragToken(WeakEntity<Root>);

/// The drag's view: nothing (the window draws the dragged tabs itself, and the system nothing once it carries them).
struct NoGhost;

impl Render for NoGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// Tabs carried by a system drag.
#[derive(Debug, PartialEq)]
pub(super) struct Carried {
    pub(crate) pid: Pid,
    /// Session id of their window.
    pub(crate) window: WindowId,
    pub(crate) ids: Vec<TabId>,
}

impl Carried {
    /// The path that names the tabs: `<temp>/filemar-tabs.<pid>.<window>.<id>-<id>…`.
    fn path(&self) -> PathBuf {
        let ids: Vec<String> = self.ids.iter().map(TabId::to_string).collect();
        std::env::temp_dir().join(format!("{MARKER}{}.{}.{}", self.pid, self.window, ids.join("-")))
    }

    fn parse(path: &Path) -> Option<Carried> {
        let rest = path.file_name()?.to_str()?.strip_prefix(MARKER)?;
        let mut parts = rest.splitn(3, '.');
        let pid = parts.next()?.parse().ok()?;
        let window: WindowId = parts.next()?.parse().ok()?;
        let ids: Option<Vec<TabId>> = parts.next()?.split('-').map(|id| id.parse().ok()).collect();
        Some(Carried { pid, window, ids: ids.filter(|ids| !ids.is_empty())? })
    }

    /// The tabs a drag from outside carries (`None`: it carries files).
    pub(super) fn from_paths(paths: &ExternalPaths) -> Option<Carried> {
        match paths.paths() {
            [one] => Carried::parse(one),
            _ => None,
        }
    }
}

/// A press on a tab or chip may become a system drag when the tab drag leaves the window (only where window
/// positions are unknown; elsewhere the window follows the drag).
pub(super) fn system_drag<E: StatefulInteractiveElement>(el: E, cx: &Context<Root>) -> E {
    if Windows::get(cx).positions_known {
        return el;
    }
    el.on_drag(TabDragToken(cx.weak_entity()), |_, _, _, cx| cx.new(|_| NoGhost))
        .external_drag_payload::<TabDragToken>(payload)
}

/// What the system carries once the tab drag left the window: the dragged tabs, if the drag is out of the bar.
fn payload(token: &TabDragToken, _: &mut Window, cx: &mut App) -> Option<ExternalDragPayload> {
    let root = token.0.upgrade()?;
    let root = root.read(cx);
    let drag = root.workspace.tabs.bar().drag().filter(|d| d.detached())?;
    let carried = Carried { pid: Pid::current(), window: root.id, ids: drag.ids().to_vec() };
    Some(ExternalDragPayload::Files(FileDragPaths::new([(carried.path(), false)])))
}

/// A drop of `paths` on window `window`: when it carries tabs, they come to this window at the pointer's x (and
/// the drop is handled).
pub(super) fn drop_carried_tabs(paths: &ExternalPaths, window: &mut Window, cx: &mut App) -> bool {
    let Some(carried) = Carried::from_paths(paths) else { return false };
    let x = f32::from(window.mouse_position().x);
    if let Some(root) = window.root::<Root>().flatten() {
        root.update(cx, |root, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| w.moves().take_carried(carried, x, wcx))
        });
    }
    true
}

/// Whether a drag from outside carries tabs (no drop target highlights for it).
pub(super) fn carries_tabs(paths: &ExternalPaths) -> bool {
    Carried::from_paths(paths).is_some()
}

/// While carried tabs show their gap: an element whose paint closes it when the drag leaves or ends.
pub(super) fn carried_tracker(tabs: &Tabs, cx: &mut Context<Root>) -> Option<gpui::AnyElement> {
    tabs.bar().incoming()?;
    let weak = cx.weak_entity();
    let tracker = canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let weak = weak.clone();
            window.on_mouse_event(move |e: &FileDropEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && matches!(e, FileDropEvent::Exited | FileDropEvent::Ended) {
                    let _ = weak.update(cx, |root, cx| {
                        root.with_part(workspace::at, window, cx, |w, wcx| w.moves().tab_hover(None, wcx))
                    });
                }
            });
        },
    );
    Some(tracker.absolute().size_0().into_any_element())
}

impl TabMoves<'_> {
    /// Carried tabs were dropped on this window at x `x`: their window gives them here.
    fn take_carried(&mut self, carried: Carried, x: f32, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.tab_hover(None, wcx);
        let Carried { pid, window: from, ids } = carried;
        let to = *wcx.read.id();
        if pid != Pid::current() {
            crate::window_list::process(wcx.cx).take_from_peer(pid, from, ids, to, x, wcx.cx);
            return;
        }
        let Some(handle) =
            Windows::get(wcx.cx).handle_of(&from).filter(|_| from != to).and_then(|h| h.downcast::<Root>())
        else {
            return;
        };
        wcx.cx.defer(move |cx| {
            let _ =
                handle.update(cx, |root, window, cx| root.give_tabs_to(ids, &WindowRef::own(to), Some(x), window, cx));
        });
    }

    /// A drag from outside moved over this window: carried tabs show the gap where they would land.
    pub(super) fn carried_moved(&mut self, e: &DragMoveEvent<ExternalPaths>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        if let Some(carried) = Carried::from_paths(e.drag(wcx.cx)) {
            self.tab_hover(Some(Incoming { x: f32::from(e.event.position.x), count: carried.ids.len() }), wcx);
        }
    }

    /// The system ended this window's tab drag outside it: a filemar window that took the tabs asked for them meanwhile
    /// (or does so shortly); the ones still here open in a new window.
    pub(super) fn system_drag_ended(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let Some(end) = self.tabs.release_drag() else { return };
        wcx.request(WindowRequest::ClearHoverTarget);
        wcx.cx.notify();
        let DragEnd::Detach { ids, .. } = end else { return };
        wcx.cx
            .spawn_in(wcx.window, async move |root, cx| {
                cx.background_executor().timer(TAKEN_WAIT).await;
                let _ = root.update_in(cx, |root, window, cx| {
                    root.with_part(workspace::at, window, cx, |w, wcx| {
                        let left: Vec<TabId> =
                            ids.into_iter().filter(|&id| w.tabs.strip().position_of(id).is_some()).collect();
                        if !left.is_empty() {
                            w.moves().move_to_new_window(left, wcx);
                        }
                    })
                });
            })
            .detach();
    }
}
