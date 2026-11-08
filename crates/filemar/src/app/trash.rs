//! The recycle bin / trash in the window: opening it, restoring the selected items, deleting them for good and
//! emptying it. Deleting from the trash cannot be undone, so it is asked first (the list does the work on a
//! worker and reads the trash again).

use super::Root;
use crate::commands::Cmd;
use crate::dialogs::confirm::Confirm;
use crate::shared::Shared;
use filemar_core::i18n::t;
use filemar_core::tf;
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
                if let Some(list) = list {
                    list.update(cx, |l, cx| l.restore_selected(cx));
                }
            }
            Cmd::Delete | Cmd::DeletePermanently if in_trash => {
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

    /// Asks before deleting `n` selected trash items (`None`: emptying the trash) for good.
    pub(super) fn confirm_purge(&mut self, n: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let trash = t(Shared::get(cx).platform.capabilities().trash_name);
        let (title, button) = match n {
            Some(1) => (t("Delete this item permanently?").to_owned(), t("Delete").to_owned()),
            Some(n) => (tf!("Delete these {} items permanently?", n), tf!("Delete {} items", n)),
            None => (tf!("Empty the {}?", trash), tf!("Empty the {}", trash)),
        };
        let text = t("This cannot be undone.");
        let confirm = cx.new(|cx| Confirm::new(title, text, vec![button.into(), t("Cancel").into()], cx));
        self.open_confirm(
            confirm,
            move |root, answer, _, cx| {
                let Some(list) = root.active_list().filter(|_| answer == 0) else { return };
                list.update(cx, |l, cx| match n {
                    Some(_) => l.purge_selected(cx),
                    None => l.empty_trash(cx),
                });
            },
            window,
            cx,
        );
    }
}
