//! Tab drags between windows where filemar cannot tell window positions (Wayland). There a window sees the pointer
//! only while it is over it, so a tab drag that leaves its window is handed to the system like a file drag: the
//! tabs get a GPUI drag with an external payload, a path that names them ([`Carried`]: process, window, tab ids –
//! no such file exists). A filemar window the drag passes shows the gap where the tabs would land; a drop there asks
//! the tabs' window (in this process, or another filemar process through the peers) to give them, at the drop's
//! x. When the system ends the drag and no window took the tabs, they open in a new window, like a drop next to all
//! windows. Elsewhere (Windows, X11) the window follows the drag itself and finds the target by its position.

use super::Root;
use crate::tabs::drag::DragEnd;
use crate::windows::Windows;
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
pub struct Carried {
    pub pid: u32,
    /// Session id of their window.
    pub window: String,
    pub ids: Vec<u64>,
}

impl Carried {
    /// The path that names the tabs: `<temp>/filemar-tabs.<pid>.<window>.<id>-<id>…`.
    fn path(&self) -> PathBuf {
        let ids: Vec<String> = self.ids.iter().map(u64::to_string).collect();
        std::env::temp_dir().join(format!("{MARKER}{}.{}.{}", self.pid, self.window, ids.join("-")))
    }

    fn parse(path: &Path) -> Option<Carried> {
        let rest = path.file_name()?.to_str()?.strip_prefix(MARKER)?;
        let mut parts = rest.splitn(3, '.');
        let pid = parts.next()?.parse().ok()?;
        let window = parts.next().filter(|w| !w.is_empty())?.to_owned();
        let ids: Option<Vec<u64>> = parts.next()?.split('-').map(|id| id.parse().ok()).collect();
        Some(Carried { pid, window, ids: ids.filter(|ids| !ids.is_empty())? })
    }

    /// The tabs a drag from outside carries (`None`: it carries files).
    pub fn from_paths(paths: &ExternalPaths) -> Option<Carried> {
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
    let drag = root.tabs.bar.drag.as_ref().filter(|d| d.detached)?;
    let carried = Carried { pid: std::process::id(), window: root.id.clone(), ids: drag.ids.clone() };
    Some(ExternalDragPayload::Files(FileDragPaths::new([(carried.path(), false)])))
}

/// A drop of `paths` on window `window`: when it carries tabs, they come to this window at the pointer's x (and
/// the drop is handled).
pub fn drop_carried_tabs(paths: &ExternalPaths, window: &mut Window, cx: &mut App) -> bool {
    let Some(carried) = Carried::from_paths(paths) else { return false };
    let x = f32::from(window.mouse_position().x);
    if let Some(root) = window.root::<Root>().flatten() {
        root.update(cx, |root, cx| root.take_carried(carried, x, cx));
    }
    true
}

/// Whether a drag from outside carries tabs (no drop target highlights for it).
pub fn carries_tabs(paths: &ExternalPaths) -> bool {
    Carried::from_paths(paths).is_some()
}

impl Root {
    /// Carried tabs were dropped on this window at x `x`: their window gives them here.
    fn take_carried(&mut self, carried: Carried, x: f32, cx: &mut Context<Self>) {
        self.tab_hover(None, cx);
        let Carried { pid, window: from, ids } = carried;
        let to = self.id.clone();
        if pid != std::process::id() {
            crate::runner::take_from_peer(pid, from, ids, to, x, cx);
            return;
        }
        let Some(handle) = Windows::get(cx).handle_of(&from).filter(|_| from != to) else { return };
        cx.defer(move |cx| {
            let _ = handle.update(cx, |root, window, cx| root.give_tabs_to(ids, &to, Some(x), window, cx));
        });
    }

    /// A drag from outside moved over this window: carried tabs show the gap where they would land.
    pub(super) fn carried_tabs_moved(&mut self, e: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        if let Some(carried) = Carried::from_paths(e.drag(cx)) {
            self.tab_hover(Some((f32::from(e.event.position.x), carried.ids.len())), cx);
        }
    }

    /// While carried tabs show their gap: an element whose paint closes it when the drag leaves or ends.
    pub(super) fn carried_tracker(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        self.tabs.bar.incoming?;
        let weak = cx.weak_entity();
        let tracker = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let weak = weak.clone();
                window.on_mouse_event(move |e: &FileDropEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && matches!(e, FileDropEvent::Exited | FileDropEvent::Ended) {
                        let _ = weak.update(cx, |root, cx| root.tab_hover(None, cx));
                    }
                });
            },
        );
        Some(tracker.absolute().size_0().into_any_element())
    }

    /// The system ended this window's tab drag outside it: a filemar window that took the tabs asked for them
    /// meanwhile (or does so shortly); the ones still here open in a new window.
    pub(super) fn system_drag_ended(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(end) = self.tabs.release_drag() else { return };
        self.clear_hover_target(cx);
        cx.notify();
        let DragEnd::Detach { ids, .. } = end else { return };
        cx.spawn_in(window, async move |root, cx| {
            cx.background_executor().timer(TAKEN_WAIT).await;
            let _ = root.update_in(cx, |root, window, cx| {
                let left: Vec<u64> = ids.into_iter().filter(|&id| root.tabs.position_of(id).is_some()).collect();
                if !left.is_empty() {
                    root.move_to_new_window(left, window, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::Carried;

    #[test]
    fn carried_tabs_survive_their_path() {
        let carried = Carried { pid: 4711, window: "0a1b2c".into(), ids: vec![3, 17, 42] };
        assert_eq!(Carried::parse(&carried.path()), Some(carried));
    }

    #[test]
    fn other_paths_carry_no_tabs() {
        assert_eq!(Carried::parse(std::path::Path::new("/tmp/filemar-tabs.txt")), None);
        assert_eq!(Carried::parse(std::path::Path::new("/home/me/notes.md")), None);
    }
}
