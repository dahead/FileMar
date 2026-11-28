//! The "Dimensions" and "Duration" columns: their values are read from the file headers on a worker, only for the
//! rows that are painted (a 100,000 item folder costs nothing until it is scrolled), once per item and folder
//! read. The worker lives as long as the list and takes batches in order.

use super::FileList;
use super::content::IndexStamp;
use super::receive::Async;
use filemar_core::settings::Column;
use filemar_fs::listing::ItemIx;
use filemar_fs::usage::{self, MediaInfo};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};

/// A batch for the worker: what its item indices mean and (item, path, lowercase extension). A refresh that renumbers
/// the items changes the stamp, so facts read for the old numbers are dropped.
type Job = (IndexStamp, Vec<(ItemIx, PathBuf, String)>);

#[derive(Default)]
pub(super) struct MediaView {
    key: IndexStamp,
    info: HashMap<ItemIx, MediaInfo>,
    requested: HashSet<ItemIx>,
    worker: Option<Sender<Job>>,
}

impl FileList {
    /// What the header of `item` said, once it is read.
    pub(super) fn media_info(&self, item: ItemIx) -> Option<&MediaInfo> {
        self.core.accepts(self.media.key).then(|| self.media.info.get(&item)).flatten()
    }

    /// Asks the worker for the media facts of the painted `rows` that have none yet (details view, while a
    /// Dimensions or Duration column is shown).
    pub(super) fn request_media(&mut self, rows: Range<usize>) {
        let wanted =
            self.views.classic.header.cols.iter().any(|&(c, ..)| matches!(c, Column::Dimensions | Column::Duration));
        if !wanted || !self.has_local_items() {
            return;
        }
        let key = self.core.index_stamp();
        if self.media.key != key {
            self.media.key = key;
            self.media.info.clear();
            self.media.requested.clear();
        }
        let mut batch = Vec::new();
        for &item in &self.core.view()[rows] {
            let it = self.core.listing.item(item);
            let ext = self.core.listing.ext(item);
            if it.is_dir() || it.is_cloud_only() || !usage::has_media_info(ext) || !self.media.requested.insert(item) {
                continue;
            }
            batch.push((item, self.item_path(item), ext.to_owned()));
        }
        if batch.is_empty() {
            return;
        }
        let mut job = (key, batch);
        if let Some(worker) = &self.media.worker {
            match worker.send(job) {
                Ok(()) => return,
                // The worker ended (it could not start a thread before): start it again.
                Err(e) => job = e.0,
            }
        }
        self.media.worker = self.start_media_worker();
        if let Some(worker) = &self.media.worker {
            let _ = worker.send(job);
        }
    }

    fn start_media_worker(&self) -> Option<Sender<Job>> {
        let (tx, rx) = channel::<Job>();
        let send = self.sender();
        std::thread::Builder::new()
            .name("media-info".into())
            .spawn(move || {
                for (key, items) in rx {
                    let read =
                        items.into_iter().map(|(item, path, ext)| (item, usage::read_media(&path, &ext))).collect();
                    send(Async::Media(key, read));
                }
            })
            .ok()?;
        Some(tx)
    }

    /// Media facts arrived from the worker.
    pub(super) fn set_media(&mut self, key: IndexStamp, read: Vec<(ItemIx, MediaInfo)>) {
        if key == self.media.key && self.core.accepts(key) {
            let listing = &self.core.listing;
            self.media.info.extend(read.into_iter().filter(|(i, _)| listing.contains(*i)));
        }
    }
}
