//! The recycle bin / trash in the window: opening it, restoring the selected items, deleting them for good and
//! emptying it. Deleting from the trash cannot be undone, so it is asked first. Restoring (undoable), deleting
//! selected items and emptying run as tasks of the operations panel.

use super::dialog::Ask;
use super::file_ops;
use super::part::{WinCx, WinRead, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::dialogs::confirm::{Confirm, Proceed};
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_platform::PurgeScope;
use gpui::{App, AppContext as _};
use std::path::PathBuf;

/// Trash commands, and Delete while the trash is shown (the transfers part's); false for anything else.
pub(super) fn run(cmd: Cmd, wcx: &mut WinCx<'_, '_>) -> bool {
    let list = wcx.read.active_list();
    let cx = &mut *wcx.cx;
    let in_trash = list.as_ref().is_some_and(|l| l.read(cx).in_trash());
    match cmd {
        Cmd::OpenTrash => {
            if let Some(pane) = wcx.read.active_pane() {
                pane.update(cx, |p, cx| p.navigate(filemar_fs::path::Place::Trash, cx));
            }
        }
        Cmd::RestoreFromTrash if in_trash => {
            let selected = list.map(|l| l.read(cx).selected_trash()).unwrap_or_default();
            let ids = selected.into_iter().map(|s| s.id).collect();
            let policy = filemar_fs::transfer::ConflictPolicy::Ask;
            crate::ops::start_job(crate::ops::JobSpec::Restore { ids }, policy, wcx.read.id(), cx);
        }
        // Not while Delete acts on a row of the navigation pane.
        Cmd::Delete | Cmd::DeletePermanently if in_trash && wcx.read.pane_row().is_none() => {
            let selected = list.map(|l| l.read(cx).selected_trash()).unwrap_or_default();
            if !selected.is_empty() {
                let (ids, names) = selected.into_iter().map(|s| (s.id, s.shown)).unzip();
                confirm_purge(PurgeScope::Items(ids), names, wcx);
            }
        }
        Cmd::EmptyTrash => confirm_purge(PurgeScope::All, Vec::new(), wcx),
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

/// Deletes the trash items `scope` names (`names`: their original paths, or names where these are unknown) for good, after asking unless the setting
/// "Confirm before deleting permanently" is off.
pub(super) fn confirm_purge(scope: PurgeScope, names: Vec<PathBuf>, wcx: &mut WinCx<'_, '_>) {
    let trash = t(filemar_platform::current().capabilities().trash_name.label());
    let (title, button) = match &scope {
        PurgeScope::Items(ids) if ids.len() == 1 => {
            (t("ops.delete_item_permanently").to_owned(), t("common.delete").to_owned())
        }
        PurgeScope::Items(ids) => {
            (tn!("ops.delete_these_items_permanently", ids.len()), tn!("ops.delete_items", ids.len()))
        }
        PurgeScope::All => (tf!("ops.empty_confirm", trash), tf!("ops.empty", trash)),
    };
    let spec = crate::ops::JobSpec::Purge { scope, names };
    if !SettingsStore::read(wcx.cx).windows.confirm_delete_permanently {
        purge(spec, wcx.read, wcx.cx);
        return;
    }
    let text = t("ops.cannot_undone");
    let confirm = wcx.cx.new(|cx| Confirm::proceed(title, text, button, cx).dangerous());
    let answer = move |_: &mut super::file_ops::Transfers, answer, wcx: &mut WinCx<'_, '_>| {
        if answer == Proceed::Go {
            purge(spec.clone(), wcx.read, wcx.cx)
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, file_ops::at, answer)));
}

/// Starts deleting from the trash (`spec`) as a task of the operations panel (progress, Cancel); lists showing the
/// trash read it again when it ends.
fn purge(spec: crate::ops::JobSpec, read: WinRead<'_>, cx: &mut App) {
    let policy = filemar_fs::transfer::ConflictPolicy::Ask;
    crate::ops::start_job(spec, policy, read.id(), cx);
}
