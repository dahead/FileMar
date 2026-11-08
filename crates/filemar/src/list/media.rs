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

/// A batch for the worker: load generation and (item, path, lowercase extension).
type Job = (u64, Vec<(u32, PathBuf, String)>);

#[derive(Default)]
pub(super) struct MediaView {
    generation: u64,
    info: HashMap<u32, MediaInfo>,
    requested: HashSet<u32>,
    worker: Option<Sender<Job>>,
}

impl FileList {
    /// What the header of `item` said, once it is read.
    pub(super) fn media_info(&self, item: u32) -> Option<&MediaInfo> {
        (self.media.generation == self.load_generation).then(|| self.media.info.get(&item)).flatten()
    }

    /// Asks the worker for the media facts of the painted `rows` that have none yet (details view, while a
    /// Dimensions or Duration column is shown).
    pub(super) fn request_media(&mut self, rows: Range<usize>) {
        let wanted = self
            .header
            .cols
            .iter()
            .any(|&(c, ..)| matches!(c, super::columns::Col::Std(Column::Dimensions | Column::Duration)));
        if !wanted || self.is_read_only() {
            return;
        }
        if self.media.generation != self.load_generation {
            self.media.generation = self.load_generation;
            self.media.info.clear();
            self.media.requested.clear();
        }
        let mut batch = Vec::new();
        for &item in &self.view[rows] {
            let it = self.listing.item(item as usize);
            let ext = self.listing.ext(item as usize);
            if it.is_dir() || it.is_cloud_only() || !media::has_media_info(ext) || !self.media.requested.insert(item) {
                continue;
            }
            batch.push((item, self.item_path(item as usize), ext.to_owned()));
        }
        if batch.is_empty() {
            return;
        }
        let mut job = (self.load_generation, batch);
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
                for (generation, items) in rx {
                    let read = items.into_iter().map(|(item, path, ext)| (item, media::read(&path, &ext))).collect();
                    send(Async::Media(generation, read));
                }
            })
            .ok()?;
        Some(tx)
    }

    /// Media facts arrived from the worker.
    pub(super) fn set_media(&mut self, generation: u64, read: Vec<(u32, MediaInfo)>) {
        if generation == self.media.generation {
            self.media.info.extend(read);
        }
    }
}
