//! Copying or moving given items into another folder (Copy to, the other half of a split view, a drop): items from a
//! read-only folder (an archive) are extracted first and only copied.

use super::file_ops::Transfers;
use super::part::WinCx;
use crate::action_error::Action;
use crate::ops;
use filemar_fs::path::{ItemLocation, ItemPath, Place};
use filemar_fs::transfer::TransferMode;
use filemar_i18n::{t, tf};
use filemar_ui_base::notice::Notice;
use std::path::PathBuf;

impl Transfers {
    /// Copies or moves `sources` into `target`; from a read-only folder (an archive) they are extracted first and
    /// only copied. Nothing happens for a target that cannot take items (a virtual folder, inside an archive).
    pub(super) fn transfer_items_to(
        &mut self,
        mode: TransferMode,
        sources: Vec<ItemLocation>,
        read_only: bool,
        target: Place,
        wcx: &mut WinCx<'_, '_>,
    ) {
        let Some(target) = target.item_path().filter(|_| !sources.is_empty()).map(ItemPath::into_path_buf) else {
            return;
        };
        if read_only {
            if mode == TransferMode::Copy {
                // Extracted first, then copied (like a drop of ZIP items).
                let work = move || crate::remote_files::materialize(&sources);
                filemar_ui_base::worker::run(wcx.cx, "zip-copy", work, |root, result, cx| match result {
                    None => {}
                    Some(Ok(paths)) => {
                        let paths = paths.into_iter().map(PathBuf::from).collect();
                        ops::transfer(TransferMode::Copy, paths, target, &root.id, cx);
                    }
                    Some(Err(e)) => root.show_message(Notice::failure(Action::Extract.failed(e)), cx),
                });
            } else {
                let text = match crate::commands::keymap::shortcut_label(crate::commands::Cmd::Copy, wcx.cx) {
                    Some(keys) => tf!("app.archive_items_copy_key", keys),
                    None => t("app.archive_items_copy").to_owned(),
                };
                self.show_message(Notice::info(text), wcx.cx);
            }
            return;
        }
        let paths = sources.iter().map(ItemLocation::to_path_buf).collect();
        ops::transfer(mode, paths, target, wcx.read.id(), wcx.cx);
    }
}
