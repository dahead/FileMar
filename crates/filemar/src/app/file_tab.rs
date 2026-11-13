//! Files in tabs of their own (plugin API 0.7, `crate::viewer`): a file path entered in the address bar, or handed to
//! a plugin's `navigate` (API 0.8), opens the file in a new tab when a plugin shows its type (or shows the tab already
//! showing it). A file's tab never navigates: going to a folder from it, Up and "Show in folder" open the folder in a
//! new tab. Closing a tab with unsaved changes asks first (Save, Don't save, Cancel); closing many tabs at once leaves
//! such tabs open; the window asks before it closes.

use super::Root;
use crate::commands::Cmd;
use crate::dialogs::confirm::Confirm;
use crate::tabs::Tab;
use crate::viewer::{FileView, ViewEvent};
use filemar_core::i18n::t;
use filemar_core::session::TabState;
use gpui::{App, AppContext as _, Context, Entity, Window};
use std::path::PathBuf;

/// What waits for the answer about unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AfterUnsaved {
    CloseTab(u64),
    CloseWindow,
}

impl Root {
    /// The active tab's viewer, when it shows a file.
    pub(super) fn active_file(&self) -> Option<&Entity<FileView>> {
        self.tabs.active_tab().file.as_ref()
    }

    /// Opens `path` in a new tab of its own (where new tabs open) and shows it. A tab of this window that already
    /// shows the file is shown instead and reads the file again (not over unsaved changes).
    pub(super) fn open_file_tab(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let case = crate::shared::Shared::get(cx).platform.path_case();
        let same = |t: &Tab| t.is_file() && case.eq(&t.path.to_string_lossy(), &path.to_string_lossy());
        if let Some(index) = self.tabs.tabs.iter().position(same) {
            let tab = &self.tabs.tabs[index];
            if let (Some(file), false) = (tab.file.clone(), tab.unsaved.get()) {
                file.update(cx, |f, cx| f.reload(cx));
            }
            self.activate_tab(index, window, cx);
            return;
        }
        let index = self.tabs.open(path, None, None, true);
        self.tabs.tabs[index].saved.file_view = true;
        self.activate_tab(index, window, cx);
    }

    /// Makes the viewer of the active tab when it shows a file (a restored tab, one just opened); true for a file's
    /// tab, which has no file list.
    pub(super) fn ensure_file_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let tab = self.tabs.active_tab();
        if !tab.is_file() {
            return false;
        }
        if tab.file.is_none() {
            let (id, path) = (tab.id, tab.path.clone());
            let view = cx.new(|cx| FileView::new(path, cx));
            self.attach_file_view(id, view, window, cx);
        }
        true
    }

    /// Gives tab `id` its viewer (a new one, or one parked while the tab moved here from another window).
    pub(super) fn attach_file_view(
        &mut self,
        id: u64,
        view: Entity<FileView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sub = cx.subscribe_in(&view, window, move |root, _, event: &ViewEvent, window, cx| {
            root.file_event(id, *event, window, cx)
        });
        self.list_subs.push((id, sub));
        let unsaved = view.read(cx).unsaved_flag();
        if let Some(tab) = self.tabs.tabs.iter_mut().find(|t| t.id == id) {
            (tab.file, tab.unsaved) = (Some(view), unsaved);
        }
    }

    /// Takes over the viewers parked in `states` (tabs that came from another window or from the tray, in the order
    /// of `ids`), so unsaved changes move along.
    pub(super) fn adopt_file_views(
        &mut self,
        ids: &[u64],
        states: &[TabState],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (id, state) in ids.iter().zip(states).filter(|(_, s)| s.file_view_live != 0) {
            if let Some(view) = crate::viewer::unpark(state.file_view_live, cx) {
                self.attach_file_view(*id, view, window, cx);
            }
            if let Some(tab) = self.tabs.tabs.iter_mut().find(|t| t.id == *id) {
                tab.saved.file_view_live = 0;
            }
        }
    }

    fn file_event(&mut self, id: u64, event: ViewEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ViewEvent::Changed => {}
            ViewEvent::SavedForClose => {
                if let Some(after) = self.after_unsaved.take() {
                    self.carry_out(after, window, cx);
                }
            }
            ViewEvent::ShowInFolder => {
                if let Some(tab) = self.tabs.tabs.iter().find(|t| t.id == id) {
                    self.show_file_in_folder(tab.path.clone(), window, cx);
                }
            }
        }
        cx.notify();
    }

    /// The file's folder in a new tab with the file selected.
    fn show_file_in_folder(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else { return };
        let index = self.tabs.open(folder.to_path_buf(), None, None, true);
        self.tabs.tabs[index].pending_select = Some(name.to_string_lossy().into_owned());
        self.activate_tab(index, window, cx);
    }

    /// Navigation in a file's tab (the navigation bar, the navigation pane, Up): the folder opens in a new tab.
    /// False in other tabs.
    pub(super) fn file_tab_go(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.tabs.active_tab().is_file() {
            return false;
        }
        let index = self.tabs.open(path, None, None, true);
        self.activate_tab(index, window, cx);
        true
    }

    /// Up in a file's tab: its folder in a new tab with the file selected. False in other tabs.
    pub(super) fn file_tab_up(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let tab = self.tabs.active_tab();
        if !tab.is_file() {
            return false;
        }
        self.show_file_in_folder(tab.path.clone(), window, cx);
        true
    }

    /// Whether Save, Allow editing and Refresh can run in a file's tab (`None`: another command or tab).
    pub(super) fn file_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let file = self.active_file().map(|f| f.read(cx));
        match cmd {
            Cmd::Save => Some(file.is_some_and(FileView::can_save)),
            Cmd::AllowEditing => Some(file.is_some_and(FileView::can_edit)),
            Cmd::Refresh if file.is_some() => Some(true),
            _ => None,
        }
    }

    pub(super) fn file_command_checked(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let file = self.active_file()?.read(cx);
        (cmd == Cmd::AllowEditing).then(|| file.editing())
    }

    /// Menu entries left out now: the Shell commands that cannot run, Save and Allow editing outside a file's tab.
    pub(super) fn entry_hidden(&self, cmd: Cmd) -> bool {
        self.shell_entry_hidden(cmd)
            || (matches!(cmd, Cmd::Save | Cmd::AllowEditing) && !self.tabs.active_tab().is_file())
    }

    /// Runs the commands of a file's tab; false for other commands and tabs.
    pub(super) fn run_file_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(file) = self.active_file().cloned() else { return false };
        match cmd {
            Cmd::Save => file.update(cx, |f, cx| f.save(false, cx)),
            Cmd::AllowEditing => file.update(cx, |f, cx| {
                let on = !f.editing();
                f.set_editing(on, window, cx);
            }),
            Cmd::Refresh => file.update(cx, |f, cx| f.reload(cx)),
            Cmd::ParentFolder => return self.file_tab_up(window, cx),
            _ => return false,
        }
        true
    }

    /// Closing tab `id`, or the window (`None`), waits for an answer when a file there has unsaved changes: asks
    /// about the first one and returns true.
    pub(super) fn ask_unsaved(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(i) = self.tabs.tabs.iter().position(|t| id.is_none_or(|id| t.id == id) && t.unsaved.get()) else {
            return false;
        };
        let (tab_id, name) = (self.tabs.tabs[i].id, self.tabs.tabs[i].folder_title().into_owned());
        let after = match id {
            Some(id) => AfterUnsaved::CloseTab(id),
            None => AfterUnsaved::CloseWindow,
        };
        self.activate_tab(i, window, cx);
        let title = filemar_core::tf!("Save the changes to “{}”?", name);
        let buttons = vec![t("Save").into(), t("Don't save").into(), t("Cancel").into()];
        let text = t("Your changes are lost if you don't save them.");
        let confirm = cx.new(|cx| Confirm::new(title, text, buttons, cx));
        self.open_confirm(
            confirm,
            move |root, answer, window, cx| {
                let Some(file) = root.tabs.tabs.iter().find(|t| t.id == tab_id).and_then(|t| t.file.clone()) else {
                    return;
                };
                match answer {
                    0 => {
                        root.after_unsaved = Some(after);
                        file.update(cx, |f, cx| f.save(true, cx));
                    }
                    1 => {
                        file.update(cx, |f, _| f.discard());
                        root.carry_out(after, window, cx);
                    }
                    _ => {}
                }
            },
            window,
            cx,
        );
        true
    }

    /// Goes on with what waited for the answer about unsaved changes (the window asks again for the next file).
    fn carry_out(&mut self, after: AfterUnsaved, window: &mut Window, cx: &mut Context<Self>) {
        match after {
            AfterUnsaved::CloseTab(id) => self.tab_cmd(crate::tabs::menu::TabCmd::Close(id), window, cx),
            AfterUnsaved::CloseWindow => self.close_window(window, cx),
        }
    }
}

/// The viewer of `tab` leaves it and is parked under a key in `state`, for the window receiving the tab.
pub(super) fn park_file_view(tab: &mut Tab, state: &mut TabState, cx: &mut App) {
    if let Some(view) = tab.file.take() {
        state.file_view_live = crate::viewer::park(view, cx);
    }
}
