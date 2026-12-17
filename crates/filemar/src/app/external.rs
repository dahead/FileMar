//! Copying or moving given items into another folder (Copy to, the other half of a split view, a drop): items from a
//! read-only folder (an archive) are extracted first and only copied.

use super::file_ops::Transfers;
use super::part::WinCx;
use crate::action_error::Action;
use crate::ops;
use filemar_fs::path::{ItemAccess, ItemLocation, ItemPath, Place};
use filemar_fs::transfer::TransferMode;
use filemar_i18n::{t, tf};
use filemar_ui_base::notice::Notice;

/// The items a transfer takes and what it may do with them: move them away, or only read them (an archive's
/// entries).
pub(super) struct TransferSources {
    pub(super) items: Vec<ItemLocation>,
    pub(super) access: ItemAccess,
}

impl Transfers {
    /// Copies or moves `sources` into `target`; from a read-only folder (an archive) they are extracted first and
    /// only copied. Nothing happens for a target that cannot take items (a virtual folder, inside an archive).
    pub(super) fn transfer_items_to(
        &mut self,
        mode: TransferMode,
        sources: TransferSources,
        target: Place,
        wcx: &mut WinCx<'_, '_>,
    ) {
        let TransferSources { items: sources, access } = sources;
        let Some(target) = target.item_path().filter(|_| !sources.is_empty()) else {
            return;
        };
        if access == ItemAccess::ReadOnly {
            if mode == TransferMode::Copy {
                // Extracted first, then copied (like a drop of ZIP items).
                let work = move || crate::remote_files::materialize(&sources);
                filemar_ui_base::worker::run(wcx.cx, "zip-copy", work, |root, result, cx| match result {
                    None => {}
                    Some(Ok(paths)) => {
                        let items = paths.into_iter().map(ItemPath::Local).collect();
                        ops::transfer(TransferMode::Copy, items, target, &root.id, cx);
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
        // Not read-only: every item is on this computer or on a server.
        let items = sources.iter().filter_map(ItemLocation::item_path).collect();
        ops::transfer(mode, items, target, wcx.read.id(), wcx.cx);
    }
}
