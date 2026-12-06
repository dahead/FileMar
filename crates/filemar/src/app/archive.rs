//! The archives an archive command acts on (Extract here, Extract to): the selected files that can be extracted.

use crate::list::ListPane;
use filemar_fs::archive::ArchiveFile;
use gpui::{App, Entity};

/// The selected files on this computer that can be extracted (archives of any known format).
pub(super) fn selected_archives(pane: Option<Entity<ListPane>>, cx: &App) -> Vec<ArchiveFile> {
    let Some(pane) = pane else { return Vec::new() };
    let items = pane.read(cx).shown(cx).targets().items;
    let file = |item: filemar_fs::path::Item| ArchiveFile::of(crate::archive::local_path(&item.path)?);
    items.into_iter().filter(|i| !i.is_folder()).filter_map(file).collect()
}
