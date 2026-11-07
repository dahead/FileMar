//! Tabs and groups moving between windows by command (group menu "Move group to window", the settings page), tab
//! commands for another window, and the list of open windows in [`crate::app::Shared::windows`].

use super::{Runner, WindowState};
use crate::app::{TabBundle, WindowInfo};
use crate::tabs::menu::TabCmd;
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

impl Runner {
    /// The window with session id `id`.
    pub(super) fn window_by_session(&self, id: &str) -> Option<WindowId> {
        self.windows.iter().find(|(_, state)| state.app.id == id).map(|(wid, _)| *wid)
    }

    /// A new window joins the list the other windows see (its tabs follow after its first frame).
    pub(super) fn list_window(&mut self, session_id: &str) {
        if !self.shared.windows.iter().any(|w| w.id == session_id) {
            self.shared.windows.push(WindowInfo { id: session_id.to_owned(), ..Default::default() });
        }
        if let Some(peers) = &self.peers {
            peers.announce();
        }
    }

    /// Removes window `id` from the runner and the window list; the caller decides what happens to its state.
    pub(super) fn forget_window(&mut self, id: WindowId) -> Option<WindowState> {
        let state = self.windows.remove(&id)?;
        self.order.retain(|w| *w != id);
        self.shared.windows.retain(|w| w.id != state.app.id);
        self.shared.session_dirty = true;
        if let Some(peers) = &self.peers {
            peers.announce();
        }
        self.release_unused_gpu();
        Some(state)
    }

    /// `bundle` moves to the window with session id `target` – or to a new window if it closed meanwhile.
    pub(super) fn give_tabs_to(
        &mut self,
        event_loop: &ActiveEventLoop,
        source: WindowId,
        bundle: TabBundle,
        target: &str,
    ) {
        match self.window_by_session(target) {
            Some(id) => {
                if let Some(state) = self.windows.get_mut(&id) {
                    state.app.receive_tabs(bundle, None);
                }
                self.show_window(id);
                self.shared.session_dirty = true;
            }
            None => self.open_tabs_window(event_loop, bundle, Some(source), None),
        }
    }

    /// Every tab of `source` moves to the window with session id `target`; `source` closes (not as a closed window).
    /// A window of another process takes them the same way.
    pub(super) fn merge_into(&mut self, event_loop: &ActiveEventLoop, source: WindowId, target: &str) {
        if self.window_by_session(target).is_none() && self.shared.peers.iter().any(|w| w.id == target) {
            let Some(mut state) = self.forget_window(source) else { return };
            if let Some(bundle) = self.give_to_peer(target, state.app.take_all_tabs()) {
                self.open_tabs_window(event_loop, bundle, None, None);
            }
            return;
        }
        let Some(id) = self.window_by_session(target).filter(|id| *id != source) else { return };
        let Some(mut state) = self.forget_window(source) else { return };
        let bundle = state.app.take_all_tabs();
        if let Some(target) = self.windows.get_mut(&id) {
            target.app.receive_tabs(bundle, None);
        }
        self.show_window(id);
    }

    /// A tab command for the window with session id `target`; it acts on it in its next frame.
    pub(super) fn send_tab_cmd(&mut self, target: &str, cmd: TabCmd) {
        let Some(id) = self.window_by_session(target) else { return };
        if let Some(state) = self.windows.get_mut(&id) {
            state.app.apply_tab_cmd(cmd);
            state.window.request_redraw();
        }
    }
}
