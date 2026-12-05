//! The "Dimensions" and "Duration" columns: their values are read from the file headers on a worker, only for the
//! rows that are painted (a 100,000 item folder costs nothing until it is scrolled), once per item and folder
//! read. The worker lives as long as the list and takes batches in order.

use crate::list::FileList;
use filemar_core::settings::Column;
use filemar_fs::path::Place;
use filemar_fs::usage;
use std::ops::Range;

impl FileList {
    /// Asks the worker for the media facts of the painted `rows` that have none yet, while the details view shows
    /// a column of them ([`shows_media`]).
    pub(in crate::list) fn request_media(&mut self, rows: Range<usize>) {
        if !self.core.place().is_some_and(Place::items_local) {
            return;
        }
        let key = self.core.content().index_stamp();
        self.annotations.facts_mut().ask_media(key);
        let mut batch = Vec::new();
        for &item in &self.core.shown().view()[rows] {
            let it = self.core.listing().item(item);
            let Some(ext) = self.core.listing().ext(item) else { continue };
            if it.is_dir()
                || it.is_cloud_only()
                || !usage::has_media_info(ext)
                || !self.annotations.facts_mut().wants_media(item)
            {
                continue;
            }
            batch.push((item, self.item_path(item), ext.clone()));
        }
        if batch.is_empty() {
            return;
        }
        let link = &self.link;
        self.annotations.facts_mut().send_media((key, batch), || link.sender());
    }
}

/// Whether `columns` (the details view's shown ones) hold a column of media facts (Dimensions, Duration).
pub(in crate::list) fn shows_media(mut columns: impl Iterator<Item = Column>) -> bool {
    columns.any(|c| matches!(c, Column::Dimensions | Column::Duration))
}
