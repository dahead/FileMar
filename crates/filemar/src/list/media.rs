//! The "Dimensions" and "Duration" columns: their values are read from the file headers on a worker, only for the
//! rows that are painted (a 100,000 item folder costs nothing until it is scrolled), once per item and folder
//! read. The worker lives as long as the list and takes batches in order.

use super::FileList;
use super::receive::Async;
use filemar_core::media::{self, MediaInfo};
use filemar_core::settings::Column;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};

/// What the item indices of a batch mean: (load generation, index epoch). A refresh that renumbers the items
/// changes it, so facts read for the old numbers are dropped.
pub(super) type MediaKey = (u64, u64);

/// A batch for the worker: key and (item, path, lowercase extension).
type Job = (MediaKey, Vec<(u32, PathBuf, String)>);

#[derive(Default)]
pub(super) struct MediaView {
    key: MediaKey,
    info: HashMap<u32, MediaInfo>,
    requested: HashSet<u32>,
    worker: Option<Sender<Job>>,
}

impl FileList {
    fn media_key(&self) -> MediaKey {
        (self.core.load_generation, self.core.index_epoch)
    }

    /// What the header of `item` said, once it is read.
    pub(super) fn media_info(&self, item: u32) -> Option<&MediaInfo> {
        (self.media.key == self.media_key()).then(|| self.media.info.get(&item)).flatten()
    }

    /// Asks the worker for the media facts of the painted `rows` that have none yet (details view, while a
    /// Dimensions or Duration column is shown).
    pub(super) fn request_media(&mut self, rows: Range<usize>) {
        let wanted =
            self.views.classic.header.cols.iter().any(|&(c, ..)| matches!(c, Column::Dimensions | Column::Duration));
        if !wanted || !self.has_local_items() {
            return;
        }
        let key = self.media_key();
        if self.media.key != key {
            self.media.key = key;
            self.media.info.clear();
            self.media.requested.clear();
        }
        let mut batch = Vec::new();
        for &item in &self.core.view[rows] {
            let it = self.core.listing.item(item as usize);
            let ext = self.core.listing.ext(item as usize);
            if it.is_dir() || it.is_cloud_only() || !media::has_media_info(ext) || !self.media.requested.insert(item) {
                continue;
            }
            batch.push((item, self.item_path(item as usize), ext.to_owned()));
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
                    let read = items.into_iter().map(|(item, path, ext)| (item, media::read(&path, &ext))).collect();
                    send(Async::Media(key, read));
                }
            })
            .ok()?;
        Some(tx)
    }

    /// Media facts arrived from the worker.
    pub(super) fn set_media(&mut self, key: MediaKey, read: Vec<(u32, MediaInfo)>) {
        if key == self.media.key && key == self.media_key() {
            self.media.info.extend(read);
        }
    }
}
