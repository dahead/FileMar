//! The "Dimensions" and "Duration" columns: their values are read from the file headers on a worker, only for the
//! rows that are painted (a 100,000 item folder costs nothing until it is scrolled), once per item and folder
//! read. The worker lives as long as the list and takes batches in order.

use super::facts::{MediaFile, MediaJob};
use crate::list::FileList;
use filemar_core::settings::Column;
use filemar_fs::listing::Rows;
use filemar_fs::path::Place;
use filemar_fs::usage::MediaFormat;

impl FileList {
    /// Asks the worker for the media facts of the painted `rows` that have none yet, while the details view shows
    /// a column of them ([`shows_media`]).
    pub(in crate::list) fn request_media(&mut self, rows: Rows) {
        if !self.core.place().is_some_and(Place::items_local) {
            return;
        }
        let key = self.core.content().index_stamp();
        self.annotations.facts_mut().ask_media(key);
        let mut batch = Vec::new();
        for &item in rows.items(self.core.shown().view()) {
            let it = self.core.listing().item(item);
            let Some(format) = self.core.listing().ext(item).and_then(MediaFormat::of) else { continue };
            if it.is_dir() || it.is_cloud_only() || !self.annotations.facts_mut().wants_media(item) {
                continue;
            }
            batch.push(MediaFile { item, path: self.item_path(item), format });
        }
        if batch.is_empty() {
            return;
        }
        let link = &self.link;
        self.annotations.facts_mut().send_media(MediaJob { stamp: key, files: batch }, || link.sender());
    }
}

/// Whether `columns` (the details view's shown ones) hold a column of media facts (Dimensions, Duration).
pub(in crate::list) fn shows_media(mut columns: impl Iterator<Item = Column>) -> bool {
    columns.any(|c| matches!(c, Column::Dimensions | Column::Duration))
}
