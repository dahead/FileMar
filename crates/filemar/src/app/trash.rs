//! The recycle bin / trash in the window: opening it, restoring the selected items, deleting them for good and
//! emptying it. Deleting from the trash cannot be undone, so it is asked first. Restoring (undoable), deleting
//! selected items and emptying run as tasks of the operations panel.

use super::Root;
use crate::commands::Cmd;
use crate::dialogs::confirm::Confirm;
use crate::shared::Shared;
use filemar_core::i18n::t;
use filemar_core::{tf, tn};
use gpui::{AppContext as _, Context, Window};

impl Root {
    /// Trash commands, and Delete while the trash is shown; false for anything else.
    pub(super) fn run_trash_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let list = self.active_list();
        let in_trash = list.as_ref().is_some_and(|l| l.read(cx).in_trash());
        match cmd {
            Cmd::OpenTrash => {
                if let Some(list) = list {
                    let trash = std::path::PathBuf::from(filemar_core::virtual_folder::TRASH);
                    list.update(cx, |l, cx| l.navigate(trash, cx));
                }
            }
            Cmd::RestoreFromTrash if in_trash => {
                let ids = list.map(|l| l.read(cx).selected_trash_ids()).unwrap_or_default();
                let policy = filemar_core::file_ops::ConflictPolicy::Ask;
                crate::ops::start_job(crate::ops::JobSpec::Restore { ids }, policy, &self.id, cx);
            }
            // Not while Delete acts on a row of the navigation pane.
            Cmd::Delete | Cmd::DeletePermanently if in_trash && self.pane_target().is_none() => {
                let n = list.map_or(0, |l| l.read(cx).selected_count());
                if n > 0 {
                    self.confirm_purge(Some(n), window, cx);
                }
            }
            Cmd::EmptyTrash => self.confirm_purge(None, window, cx),
            _ => return false,
        }
        true
    }

    /// Whether a trash command can run now (`None`: not one).
    pub(super) fn trash_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let list = self.active_list().map(|l| l.read(cx));
        let in_trash = list.is_some_and(|l| l.in_trash());
        let selected = list.is_some_and(|l| l.has_selection());
        Some(match cmd {
            Cmd::RestoreFromTrash => in_trash && selected,
            Cmd::Delete | Cmd::DeletePermanently if in_trash => selected,
            Cmd::EmptyTrash => !in_trash || list.is_some_and(|l| l.shown_count() > 0),
            Cmd::OpenTrash => !in_trash,
            _ => return None,
        })
    }

    /// Deletes `n` selected trash items (`None`: empties the trash) for good, after asking unless the setting
    /// "Confirm before deleting permanently" is off.
    pub(super) fn confirm_purge(&mut self, n: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !Shared::get(cx).settings.confirm_delete_permanently {
            self.purge(n, cx);
            return;
        }
        let trash = t(Shared::get(cx).platform.capabilities().trash_name);
        let (title, button) = match n {
            Some(1) => (t("ops.delete_item_permanently").to_owned(), t("common.delete").to_owned()),
            Some(n) => (tn!("ops.delete_these_items_permanently", n), tn!("ops.delete_items", n)),
            None => (tf!("ops.empty_confirm", trash), tf!("ops.empty", trash)),
        };
        let text = t("ops.cannot_undone");
        let buttons = vec![button.into(), t("common.cancel").into()];
        let confirm = cx.new(|cx| Confirm::new(title, text, buttons, cx).dangerous());
        self.open_confirm(
            confirm,
            move |root, answer, _, cx| {
                if answer == 0 {
                    root.purge(n, cx)
                }
            },
            window,
            cx,
        );
    }

    /// Deletes the selected trash items (`Some`) or everything in the trash for good, as a task of the operations
    /// panel (progress, Cancel); lists showing the trash read it again when it ends.
    fn purge(&mut self, n: Option<usize>, cx: &mut Context<Self>) {
        let spec = match n {
            Some(_) => {
                let Some(list) = self.active_list().map(|l| l.read(cx)) else { return };
                let (ids, names) = (list.selected_trash_ids(), list.selected_trash_originals());
                crate::ops::JobSpec::Purge { ids: Some(ids), names }
            }
            None => crate::ops::JobSpec::Purge { ids: None, names: Vec::new() },
        };
        let policy = filemar_core::file_ops::ConflictPolicy::Ask;
        crate::ops::start_job(spec, policy, &self.id, cx);
    }
}
