//! What the tab bar's model asks of the window after a tab command (tab bar, menus, keyboard, other windows), routed
//! to the part that does it: closing the window (the window link), the address field (the navigator), moving tabs to
//! other windows (the workspace), confirming to close many tabs and naming a group (the frame's overlays), a folder
//! color from the color dialog (the transfers part).

use super::Root;
use super::file_ops;
use super::frame;
use super::frame::{Frame, Overlay};
use super::navigator;
use super::navigator::Navigator;
use super::part::{WinCx, WindowRequest};
use super::window_link;
use super::window_link::WindowLink;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::tabs::group_name::{GroupNameDialog, GroupNameEvent};
use crate::tabs::menu::BarAction;
use filemar_core::session::GroupId;
use gpui::{AppContext as _, Context, Window};
use gpui_focus::PreviousFocus;

impl Root {
    pub(super) fn bar_action(&mut self, action: BarAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            BarAction::CloseWindow => self.with_part(window_link::at, window, cx, WindowLink::close),
            BarAction::FocusAddress => self.with_part(navigator::at, window, cx, Navigator::begin_edit),
            BarAction::Refresh(id) => {
                let pane = self
                    .workspace
                    .tabs
                    .strip()
                    .tabs()
                    .iter()
                    .find(|t| t.id() == id)
                    .and_then(|t| t.content().pane().cloned());
                if let Some(pane) = pane {
                    pane.update(cx, |p, cx| p.refresh_by_user(cx));
                }
            }
            BarAction::MoveToNewWindow { ids } => {
                self.with_part(workspace::at, window, cx, |w, wcx| w.moves().move_to_new_window(ids, wcx))
            }
            BarAction::MoveToWindow { ids, window: target } => self.give_tabs_to(ids, &target, None, window, cx),
            BarAction::ConfirmClose(ids, group) => {
                if self.bars.frame().overlay().is_none() {
                    self.with_part(super::frame::at, window, cx, |f, wcx| {
                        f.open_overlay(Overlay::ConfirmClose(ids, group), PreviousFocus::remember(wcx.window, wcx.cx));
                        wcx.window.focus(f.overlay_focus(), wcx.cx);
                    });
                } else {
                    self.with_part(workspace::at, window, cx, |w, wcx| w.close_now(&ids, group.as_ref(), wcx));
                }
            }
            BarAction::Detach { ids, pointer } => {
                self.with_part(workspace::at, window, cx, |w, wcx| w.moves().detach_tabs(ids, pointer, wcx))
            }
            BarAction::MergeWindow(pointer) => {
                self.with_part(workspace::at, window, cx, |w, wcx| w.moves().merge_at(pointer, wcx))
            }
            BarAction::NameGroup { group, mode } => {
                self.with_part(frame::at, window, cx, |f, wcx| f.name_group(group, mode, wcx))
            }
            BarAction::FolderColor { path, color } => SettingsStore::change(cx, |s| {
                s.list.folder_colors.set(&path, color);
            }),
            BarAction::PickFolderColor { path } => self
                .with_part(file_ops::at, window, cx, |_, wcx| super::ops_commands::pick_folder_color(vec![path], wcx)),
        }
        cx.notify();
    }
}

/// The answer to "Close 5 tabs?".
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CloseAnswer {
    Close,
    /// Cancel: the tabs stay open.
    Keep,
}

impl Frame {
    /// The answer to "Close 5 tabs?".
    pub(super) fn confirm_close(&mut self, answer: CloseAnswer, wcx: &mut WinCx<'_, '_>) {
        let Some(Overlay::ConfirmClose(ids, group)) = self.close_overlay(wcx) else { return };
        wcx.later(workspace::at, move |w, wcx| w.close_answered(&ids, group.as_ref(), answer, wcx));
    }

    /// Asks for the name and color of group `group` (new: it was just made); the answer renames it in the
    /// workspace.
    fn name_group(&mut self, group: GroupId, mode: DialogMode, wcx: &mut WinCx<'_, '_>) {
        let Some(g) = wcx.read.tabs().strip().groups().get(&group) else { return };
        let (name, color) = (g.name.clone(), g.color);
        // Before the dialog takes the keyboard.
        let previous = PreviousFocus::remember(wcx.window, wcx.cx);
        let window = &mut *wcx.window;
        let dialog = wcx.cx.new(|cx| GroupNameDialog::new(group, name.as_ref(), color, mode, window, cx));
        let sub = wcx.cx.subscribe_in(&dialog, wcx.window, |root, _, e: &GroupNameEvent, window, cx| {
            if let GroupNameEvent::Done { group, name, color } = e {
                root.with_part(workspace::at, window, cx, |w, _| {
                    w.tabs.strip_mut().groups_mut().rename(group, name.clone());
                    w.tabs.strip_mut().groups_mut().recolor(group, *color);
                });
            }
            root.with_part(frame::at, window, cx, |f, wcx| {
                f.close_overlay(wcx);
                wcx.request(WindowRequest::Notify);
            });
        });
        self.open_overlay(Overlay::GroupName(dialog, sub), previous);
    }
}
