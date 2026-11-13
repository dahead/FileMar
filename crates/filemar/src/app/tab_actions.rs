//! Tab commands of this window (tab bar, menus, keyboard, other windows) and what they ask of the window: close
//! it, move tabs to other windows, name a group, confirm closing many tabs.

use super::Root;
use super::chrome::Overlay;
use crate::shared::Shared;
use crate::tabs::group_name::{GroupName, GroupNameEvent};
use crate::tabs::menu::{self, BarAction, TabCmd};
use gpui::{AppContext as _, BorrowAppContext as _, Context, Window};
use std::rc::Rc;

impl Root {
    /// Applies a tab command like the tab bar's own (closing the last tab closes the window).
    pub fn tab_cmd(&mut self, cmd: TabCmd, window: &mut Window, cx: &mut Context<Self>) {
        // A file's tab with unsaved changes asks before it closes.
        if let TabCmd::Close(id) = cmd
            && self.ask_unsaved(Some(id), window, cx)
        {
            return;
        }
        let mut out = Vec::new();
        menu::apply(&mut self.tabs, cmd, &mut out);
        self.activate_tab(self.tabs.active, window, cx);
        self.bar_actions(out, window, cx);
    }

    /// The sender for menus: a chosen entry runs the tab command in this window.
    pub(super) fn tab_sender(&self, cx: &mut Context<Self>) -> menu::Send {
        let weak = cx.weak_entity();
        Rc::new(move |cmd, window, cx| {
            let _ = weak.update(cx, |root, cx| root.tab_cmd(cmd, window, cx));
        })
    }

    pub(super) fn bar_action(&mut self, action: BarAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            BarAction::CloseWindow => self.close_window(window, cx),
            BarAction::FocusAddress => self.begin_address_edit(window, cx),
            BarAction::Refresh(id) => {
                let list = self.tabs.tabs.iter().find(|t| t.id == id).and_then(|t| t.list.clone());
                if let Some(list) = list {
                    list.update(cx, |l, cx| l.refresh(cx));
                }
            }
            BarAction::MoveToNewWindow { ids } => self.move_to_new_window(ids, window, cx),
            BarAction::MoveToWindow { ids, window: target } => self.give_tabs_to(ids, &target, window, cx),
            BarAction::ConfirmClose(ids, group) => {
                if self.chrome.overlay.is_none() {
                    self.chrome.overlay = Some(Overlay::ConfirmClose(ids, group));
                    window.focus(&self.chrome.overlay_focus, cx);
                } else {
                    let mut out = Vec::new();
                    menu::close_now(&mut self.tabs, &ids, group.as_deref(), &mut out);
                    self.bar_actions(out, window, cx);
                }
            }
            BarAction::Detach { ids, pointer } => self.detach_tabs(ids, pointer, window, cx),
            BarAction::MergeWindow(pointer) => self.merge_at(pointer, window, cx),
            BarAction::NameGroup { group, new } => self.name_group(group, new, window, cx),
            BarAction::FolderColor { path, color } => cx.update_global::<Shared, _>(|s, _| {
                s.settings.folder_colors.set(&path, color);
                s.save_settings();
            }),
        }
        cx.notify();
    }

    /// Asks for the name and color of group `group`.
    fn name_group(&mut self, group: String, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.tabs.group(&group) else { return };
        let (name, color) = (g.name.clone(), g.color);
        let dialog = cx.new(|cx| GroupName::new(group, name, color, new, window, cx));
        let sub = cx.subscribe_in(&dialog, window, |root, _, e: &GroupNameEvent, window, cx| {
            if let GroupNameEvent::Done { group, name, color } = e {
                root.tabs.rename_group(group, name);
                root.tabs.recolor_group(group, *color);
            }
            root.chrome.overlay = None;
            root.focus_list(window, cx);
            cx.notify();
        });
        self.chrome.overlay = Some(Overlay::GroupName(dialog, sub));
    }

    /// The answer to "Close 5 tabs?".
    pub(super) fn confirm_close(&mut self, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::ConfirmClose(ids, group)) = self.chrome.overlay.take() else { return };
        if close {
            let mut out = Vec::new();
            menu::close_now(&mut self.tabs, &ids, group.as_deref(), &mut out);
            self.bar_actions(out, window, cx);
        }
        self.activate_tab(self.tabs.active, window, cx);
    }
}
