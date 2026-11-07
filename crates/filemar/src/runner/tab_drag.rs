//! Dragging tabs between windows. Two ways, depending on what the window system tells:
//! - Window positions known (Windows, X11): the source window follows the drag itself and reports the pointer
//!   ([`Request::HoverTabs`]); the window under it shows a gap where the tabs would land. On release the window
//!   asks to drop them there (`Request::DropTabs` / `MergeWindow` in `windows.rs`).
//! - Wayland (no positions): once the drag leaves its window the system carries it (`DndWindow::start_tab_drag`);
//!   windows report `TabsOver` / `TabsDrop`, the source `DragEnded`. Dropped nowhere, the tabs open in a new
//!   window. Dropped on another filemar process (`DragEnded(Move)` while the drag is still ours), the tabs wait
//!   for that process to take them (`runner::peers`).
//!
//! Windows of other processes take part in both ways, see `runner::peers`.
//!
//! [`Request::HoverTabs`]: crate::app::Request::HoverTabs

use super::Runner;
use egui::Pos2;
use filemar_platform::dnd::{DndEvent, DropEffect, DropPos};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

impl Runner {
    /// Handles the tab drag parts of a drag & drop event of window `id`; other events are returned for the window.
    pub(super) fn tab_dnd(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: DndEvent) -> Option<DndEvent> {
        match event {
            DndEvent::TabsOver { pos, .. } => {
                let count = self.native_source().map_or(1, |(_, n)| n);
                let x = self.points(id, pos)?.x;
                self.set_tab_hover(Some((id, x, count)));
                None
            }
            DndEvent::TabsDrop { pos, from } => {
                self.set_tab_hover(None);
                let x = self.points(id, pos)?.x;
                match from {
                    Some(pid) => self.take_from_peer(pid, id, x),
                    None => self.drop_native_tabs(id, x),
                }
                None
            }
            DndEvent::Leave => {
                if self.tab_hover == Some(id) {
                    self.set_tab_hover(None);
                }
                Some(DndEvent::Leave)
            }
            DndEvent::DragEnded(effect) if self.windows.get(&id).is_some_and(|s| s.app.native_tab_drag().is_some()) => {
                self.set_tab_hover(None);
                self.end_native_tab_drag(event_loop, id, effect);
                None
            }
            other => Some(other),
        }
    }

    /// A tab drag the source window follows itself: show the gap in the window under the pointer.
    /// Outside this process' windows, the window of another process under the pointer shows it.
    pub(super) fn hover_tabs(&mut self, source: WindowId, hover: Option<(Pos2, usize)>) {
        let screen = hover.and_then(|(pointer, _)| self.to_screen(source, pointer));
        let count = hover.map_or(1, |(_, n)| n);
        let target = screen.and_then(|p| self.window_at(p, Some(source))).map(|(id, x)| (id, x, count));
        self.set_tab_hover(target);
        self.hover_peer(screen.filter(|_| target.is_none()), count);
    }

    /// Moves the gap for incoming tabs to `hover` (window, x, count), clearing it in the window that had it.
    pub(super) fn set_tab_hover(&mut self, hover: Option<(WindowId, f32, usize)>) {
        let new = hover.map(|(id, ..)| id);
        if let Some(old) = self.tab_hover.filter(|old| Some(*old) != new)
            && let Some(state) = self.windows.get_mut(&old)
        {
            state.app.tab_hover(None);
            state.window.request_redraw();
        }
        self.tab_hover = new;
        if let Some((id, x, count)) = hover
            && let Some(state) = self.windows.get_mut(&id)
        {
            state.app.tab_hover(Some((x, count)));
            state.window.request_redraw();
        }
    }

    /// The window whose tab drag the system carries, and how many tabs it drags.
    fn native_source(&self) -> Option<(WindowId, usize)> {
        self.windows.iter().find_map(|(id, s)| s.app.native_tab_drag().map(|n| (*id, n)))
    }

    /// A drop position in window `id`'s points.
    fn points(&self, id: WindowId, pos: DropPos) -> Option<Pos2> {
        let state = self.windows.get(&id)?;
        let zoom = state.ctx.zoom_factor();
        let scale = if pos.physical { state.window.scale_factor() as f32 * zoom } else { zoom };
        Some(Pos2::new(pos.x / scale, pos.y / scale))
    }

    /// The carried tabs were dropped on window `target` at x `x`.
    fn drop_native_tabs(&mut self, target: WindowId, x: f32) {
        let Some((source, _)) = self.native_source() else { return };
        if source == target {
            if let Some(state) = self.windows.get_mut(&target) {
                state.app.drop_dragged_tabs_at(x);
                state.window.request_redraw();
            }
            return;
        }
        let Some(state) = self.windows.get_mut(&source) else { return };
        let Some(bundle) = state.app.take_dragged_tabs() else { return };
        let emptied = state.app.tab_count() == 0;
        self.give_tabs(target, bundle, x);
        if emptied {
            // Every tab moved: the window merges into the target (like `Request::MergeWindow`).
            self.forget_window(source);
        }
    }

    /// The carried drag ended without a filemar window taking it: the tabs open in a new window (all tabs of the
    /// window: nothing changes).
    fn end_native_tab_drag(&mut self, event_loop: &ActiveEventLoop, source: WindowId, effect: DropEffect) {
        let Some(state) = self.windows.get_mut(&source) else { return };
        state.window.request_redraw();
        let to_peer = effect == DropEffect::Move && self.peers.is_some();
        if !to_peer && state.app.drags_all_tabs() {
            state.app.cancel_tab_drag();
            return;
        }
        let Some(bundle) = state.app.take_dragged_tabs() else { return };
        if to_peer {
            // Another filemar process took the marker: it asks for the tabs; a window left without tabs closes.
            if state.app.tab_count() == 0 {
                self.forget_window(source);
            }
            self.hand_off(bundle);
        } else {
            self.open_tabs_window(event_loop, bundle, Some(source), None);
        }
    }
}
