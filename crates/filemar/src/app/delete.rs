//! Delete, the transfers part's: to the trash (undoable); permanently (Shift+Del) after a confirmation, unless the
//! setting "Confirm before deleting permanently" is off; on a server, which has no trash, always permanently and
//! always after a confirmation. The platformer view throws away into the trash, asking first for many files.

use super::dialog::Ask;
use super::file_ops;
use super::file_ops::Transfers;
use super::nav_pane;
use super::part::{WinCx, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::confirm::Confirm;
use crate::ops;
use filemar_fs::path::{ItemPath, Place};
use filemar_fs::transfer::Removal;
use filemar_i18n::t;
use filemar_view::item_targets::{DeleteMode, ItemOp};
use gpui::AppContext as _;
use std::cell::RefCell;

/// The selection, or the pane's row (a tag or saved search there is deleted as such, by the window).
pub(super) fn delete(mode: DeleteMode, wcx: &mut WinCx<'_, '_>) {
    if let Some(row) = wcx.read.pane_row().filter(|r| r.tag().is_some() || r.saved_search().is_some()) {
        let row = row.clone();
        return wcx.later(nav_pane::at, move |p, wcx| p.delete_row(&row, wcx));
    }
    let Some(targets) = wcx.read.targets(wcx.cx) else { return };
    // The holder first: a view may delete its own way (the platformer only throws away into the trash, asking
    // first for many files); else the operation below.
    let op = ItemOp::Delete(mode);
    if let Some(pane) = wcx.read.target_pane()
        && pane.update(wcx.cx, |p, cx| p.run_view_op(op, &targets, cx))
    {
        return;
    }
    let paths = targets.paths();
    if paths.is_empty() {
        return;
    }
    let remote = targets.folder.as_ref().is_some_and(Place::is_remote);
    let Some(items) = ops::items_or_refuse(&paths, &wcx.read.id().to_owned(), wcx.cx) else { return };
    if mode == DeleteMode::Trash && !remote {
        ops::remove(Removal::Trash, items, wcx.read.id(), wcx.cx);
    } else if !SettingsStore::read(wcx.cx).windows.confirm_delete_permanently && !remote {
        ops::remove(Removal::Delete, items, wcx.read.id(), wcx.cx);
    } else {
        let question = match &paths[..] {
            [one] => {
                let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                filemar_i18n::tf!("ops.permanently_delete", name)
            }
            _ => filemar_i18n::tn!("ops.permanently_delete_items", paths.len()),
        };
        let buttons = vec![t("common.delete").into(), t("common.cancel").into()];
        let text = t(if remote {
            filemar_i18n::tr_mark!("remote.delete_no_trash")
        } else {
            filemar_i18n::tr_mark!("ops.cannot_undone")
        });
        let confirm = wcx.cx.new(|cx| Confirm::new(question, text, buttons, cx).dangerous());
        confirm_then(confirm, Removal::Delete, items, wcx);
    }
}

/// Files the platformer view threw away go to the trash (undoable); `ask` tells how many files and bytes they
/// are when there are so many that the user is asked first.
pub(super) fn trash_thrown(
    paths: Vec<filemar_fs::path::LocalPath>,
    ask: Option<filemar_fs::transfer::Measured>,
    wcx: &mut WinCx<'_, '_>,
) {
    let paths = paths.into_iter().map(ItemPath::Local).collect();
    let Some(m) = ask else { return ops::remove(Removal::Trash, paths, wcx.read.id(), wcx.cx) };
    let mut size = String::new();
    filemar_ui_base::format::size_human(m.bytes, &mut size);
    let question = if m.complete {
        filemar_i18n::tn!("plat.trash_ask", m.files as usize, m.files, size)
    } else {
        filemar_i18n::tn!("plat.trash_ask_more", m.files as usize, m.files, size)
    };
    let buttons = vec![t("plat.throw_away").into(), t("common.cancel").into()];
    let confirm = wcx.cx.new(|cx| Confirm::new(question, t("plat.trash_ask_text"), buttons, cx));
    confirm_then(confirm, Removal::Trash, paths, wcx);
}

/// Asks `confirm`; its first button starts `removal` on `paths`.
fn confirm_then(confirm: gpui::Entity<Confirm>, removal: Removal, paths: Vec<ItemPath>, wcx: &mut WinCx<'_, '_>) {
    let paths = RefCell::new(paths);
    let answer = move |_: &mut Transfers, answer, wcx: &mut WinCx<'_, '_>| {
        if answer == 0 {
            ops::remove(removal, paths.take(), wcx.read.id(), wcx.cx);
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, file_ops::at, answer)));
}
