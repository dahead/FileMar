//! The archives an archive command acts on (Extract here, Extract to): the selected files that can be extracted.

use crate::list::ListPane;
use gpui::{App, Entity};
use std::path::PathBuf;

/// The selected files that can be extracted (archives).
pub(super) fn selected_zip_paths(pane: Option<Entity<ListPane>>, cx: &App) -> Vec<PathBuf> {
    let Some(pane) = pane else { return Vec::new() };
    pane.read(cx)
        .shown(cx)
        .targets()
        .items
        .into_iter()
        .filter(|i| {
            !i.is_folder() && i.path.file_name().and_then(|n| n.to_str()).is_some_and(crate::archive::is_extractable)
        })
        .map(|i| i.path)
        .collect()
}
