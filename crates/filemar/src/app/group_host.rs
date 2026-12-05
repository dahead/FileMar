//! The real [`GroupHost`] of the settings' tab groups page: every open filemar window with its groups – this
//! process' ones from the windows registry, the other processes' ones as they last reported them. Changes run as
//! tab commands in their window (in another process through a peer request), so every tab bar shows them at once.

use super::Root;
use super::workspace;
use crate::prefs::{GroupCmd, GroupHost, WindowInfo};
use crate::tabs::menu::TabCmd;
use crate::window_list::Windows;
use crate::window_ref::WindowRef;
use filemar_core::session::WindowId;
use gpui::App;
use std::rc::Rc;

pub(crate) struct WindowGroups {
    /// Session id of the window the settings are open in.
    own: WindowId,
}

impl WindowGroups {
    pub(crate) fn shared(own: &WindowId) -> Rc<dyn GroupHost> {
        Rc::new(WindowGroups { own: *own })
    }
}

impl GroupHost for WindowGroups {
    fn windows(&self, cx: &App) -> Vec<WindowInfo> {
        let own = Windows::get(cx).list.iter().map(|w| WindowInfo {
            id: WindowRef::own(w.id),
            title: w.title.clone(),
            tabs: w.tabs,
            groups: w.groups.clone(),
            own: w.id == self.own,
        });
        let peers = crate::window_list::process(cx).peer_windows(cx).into_iter().map(|p| WindowInfo {
            id: p.id,
            title: p.title,
            tabs: p.tabs,
            groups: p.groups,
            own: false,
        });
        own.chain(peers).collect()
    }

    fn apply(&self, window: &WindowRef, cmd: GroupCmd, cx: &mut App) {
        if let Some(own) = window.own_id().filter(|id| Windows::get(cx).handle_of(id).is_some()) {
            apply_local(own, cmd, cx);
        } else {
            crate::window_list::process(cx).group_cmd_to_peer(window, cmd, cx);
        }
    }
}

/// Runs `cmd` in this process' window `window` (the window tells the other processes when its groups changed).
pub(crate) fn apply_local(window: &WindowId, cmd: GroupCmd, cx: &mut App) {
    let Some(handle) = Windows::get(cx).handle_of(window).and_then(|h| h.downcast::<Root>()) else { return };
    // The settings run inside a window's update: the command runs right after it.
    cx.defer(move |cx| {
        let _ = handle.update(cx, |root: &mut Root, window, cx| {
            let cmd = match cmd {
                GroupCmd::Rename(g, name) => TabCmd::Rename(g, crate::tabs::GroupName::new(&name)),
                GroupCmd::Recolor(g, color) => TabCmd::Recolor(g, color),
                GroupCmd::Reorder(g, step) => TabCmd::ReorderGroup(g, step),
                GroupCmd::MoveToNewWindow(g) => TabCmd::MoveGroupToNewWindow(g),
                GroupCmd::MoveToWindow(g, target) => TabCmd::MoveGroupToWindow(g, target),
                GroupCmd::Ungroup(g) => TabCmd::Ungroup(g),
                GroupCmd::Close(g) => TabCmd::CloseGroup(g),
                GroupCmd::NewGroup => TabCmd::NewGroup,
            };
            root.with_part(workspace::at, window, cx, |w, wcx| w.tab_cmd(cmd, wcx));
            cx.notify();
        });
        cx.refresh_windows();
    });
}
