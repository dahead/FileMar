//! The recycle bin / trash in the window: opening it, restoring the selected items, deleting them for good and
//! emptying it. Deleting from the trash cannot be undone, so it is asked first. Restoring (undoable), deleting
//! selected items and emptying run as tasks of the operations panel.

use super::dialog::Ask;
use super::file_ops;
use super::part::{WinCx, WinRead, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::dialogs::confirm::Confirm;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use gpui::{App, AppContext as _};

/// Trash commands, and Delete while the trash is shown (the transfers part's); false for anything else.
pub(super) fn run(cmd: Cmd, wcx: &mut WinCx<'_, '_>) -> bool {
    let list = wcx.read.active_list();
    let cx = &mut *wcx.cx;
    let in_trash = list.as_ref().is_some_and(|l| l.read(cx).in_trash());
    match cmd {
        Cmd::OpenTrash => {
            if let Some(pane) = wcx.read.active_pane() {
                let trash = filemar_fs::path::Place::trash().into_path();
                pane.update(cx, |p, cx| p.navigate(trash, cx));
            }
        }
        Cmd::RestoreFromTrash if in_trash => {
            let ids = list.map(|l| l.read(cx).selected_trash_ids()).unwrap_or_default();
            let policy = filemar_fs::transfer::ConflictPolicy::Ask;
            crate::ops::start_job(crate::ops::JobSpec::Restore { ids }, policy, wcx.read.id(), cx);
        }
        // Not while Delete acts on a row of the navigation pane.
        Cmd::Delete | Cmd::DeletePermanently if in_trash && wcx.read.pane_row().is_none() => {
            let n = list.map_or(0, |l| l.read(cx).selected_count());
            if n > 0 {
                confirm_purge(Some(n), wcx);
            }
        }
        Cmd::EmptyTrash => confirm_purge(None, wcx),
        _ => return false,
    }
    true
}

/// Whether a trash command can run now (`None`: not one).
pub(super) fn enabled(cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
    let list = read.active_list();
    let list = list.as_ref().map(|l| l.read(cx));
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
pub(super) fn confirm_purge(n: Option<usize>, wcx: &mut WinCx<'_, '_>) {
    if !SettingsStore::read(wcx.cx).windows.confirm_delete_permanently {
        purge(n, wcx.read, wcx.cx);
        return;
    }
    let trash = t(filemar_platform::current().capabilities().trash_name);
    let (title, button) = match n {
        Some(1) => (t("ops.delete_item_permanently").to_owned(), t("common.delete").to_owned()),
        Some(n) => (tn!("ops.delete_these_items_permanently", n), tn!("ops.delete_items", n)),
        None => (tf!("ops.empty_confirm", trash), tf!("ops.empty", trash)),
    };
    let text = t("ops.cannot_undone");
    let buttons = vec![button.into(), t("common.cancel").into()];
    let confirm = wcx.cx.new(|cx| Confirm::new(title, text, buttons, cx).dangerous());
    let answer = move |_: &mut super::file_ops::Transfers, answer, wcx: &mut WinCx<'_, '_>| {
        if answer == 0 {
            purge(n, wcx.read, wcx.cx)
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, file_ops::at, answer)));
}

/// Deletes the selected trash items (`Some`) or everything in the trash for good, as a task of the operations
/// panel (progress, Cancel); lists showing the trash read it again when it ends.
fn purge(n: Option<usize>, read: WinRead<'_>, cx: &mut App) {
    let spec = match n {
        Some(_) => {
            let Some(list) = read.active_list() else { return };
            let list = list.read(cx);
            let (ids, names) = (list.selected_trash_ids(), list.selected_trash_originals());
            crate::ops::JobSpec::Purge { ids: Some(ids), names }
        }
        None => crate::ops::JobSpec::Purge { ids: None, names: Vec::new() },
    };
    let policy = filemar_fs::transfer::ConflictPolicy::Ask;
    crate::ops::start_job(spec, policy, read.id(), cx);
}
