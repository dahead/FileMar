//! Which shown folders have their thumbnails made ahead, at which sizes, and of which files ([`AheadRuns`]). A
//! folder's view tells the sizes by asking for the thumbnails of what it shows, or, where only folders are in view,
//! by telling the size a file's thumbnail would have there; after each of its paints the sizes it asked at are
//! compared with the ones the folder's files are made at already, and the files it shows with the ones sent to be
//! made already, so a file that comes into the folder later, or is written again, is made too ([`AheadRuns::step`]).

use filemar_fs::path::LocalPath;
use filemar_view::core::ListingStamp;
use filemar_view::icon::{IconGeneration, ThumbStamp};
use std::collections::{HashMap, HashSet};

/// A file whose thumbnail is made ahead, as it is now: written again, it is another one, made again.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct AheadFile {
    path: LocalPath,
    stamp: ThumbStamp,
}

impl AheadFile {
    pub(crate) fn new(path: LocalPath, stamp: ThumbStamp) -> AheadFile {
        AheadFile { path, stamp }
    }
}

/// Which files a list shows, as they are: equal stamps mean the same files in the same order, none of them changed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShownFiles {
    listing: ListingStamp,
    /// The version of which items are shown, in which order.
    shown: u64,
}

impl ShownFiles {
    pub(crate) fn new(listing: ListingStamp, shown: u64) -> ShownFiles {
        ShownFiles { listing, shown }
    }
}

/// The sizes and files of one shown folder.
#[derive(Default)]
struct Run {
    /// The sizes the folder's view asked thumbnails at, or told it shows them at, since its last paint was looked
    /// at.
    asked: Vec<u32>,
    /// The sizes all the folder's thumbnails are made at ahead (waiting or done).
    made: Vec<u32>,
    /// The largest size the last paint that asked for thumbnails asked at.
    shown: Option<u32>,
    /// The files sent to be made at every size of `made`, and what the list showed then; `None` while none are.
    sent: Option<(ShownFiles, HashSet<AheadFile>)>,
}

impl Run {
    /// The sizes asked at this paint replace the ones made at; returns the sizes new among them and the ones gone.
    fn take_sizes(&mut self, asked: Vec<u32>) -> (Vec<u32>, Vec<u32>) {
        if asked.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let (keep, stop): (Vec<u32>, Vec<u32>) = self.made.iter().partition(|px| asked.contains(px));
        let start: Vec<u32> = asked.into_iter().filter(|px| !keep.contains(px)).collect();
        self.made = keep.into_iter().chain(start.iter().copied()).collect();
        (start, stop)
    }

    /// What to make of the files the list shows (`files`, read only when needed): all of them at the sizes in
    /// `start`, and at the other sizes made at those not sent yet.
    fn make(&mut self, start: &[u32], shown: ShownFiles, files: impl FnOnce() -> Vec<AheadFile>) -> Vec<AheadBatch> {
        let sent_for = self.sent.as_ref().map(|(for_shown, _)| *for_shown);
        if self.made.is_empty() || (start.is_empty() && sent_for == Some(shown)) {
            return Vec::new();
        }
        let files = files();
        let sent = self.sent.take().map(|(_, sent)| sent).unwrap_or_default();
        let batches = self
            .made
            .iter()
            .map(|&px| {
                let new_size = start.contains(&px);
                let unsent = files.iter().filter(|f| new_size || !sent.contains(f));
                AheadBatch { px, files: unsent.map(|f| f.path.clone()).collect() }
            })
            .filter(|batch| !batch.files.is_empty())
            .collect();
        self.sent = Some((shown, files.into_iter().collect()));
        batches
    }
}

/// Files of a shown folder to make at one size, in the order the list shows them.
pub(super) struct AheadBatch {
    pub(super) px: u32,
    pub(super) files: Vec<LocalPath>,
}

/// What follows from a paint of a folder's view.
#[derive(Default)]
pub(super) struct AheadStep {
    /// The thumbnails to make from now on.
    pub(super) make: Vec<AheadBatch>,
    /// The sizes nothing is shown at any more: what still waits at them is dropped.
    pub(super) stop: Vec<u32>,
}

#[derive(Default)]
pub(super) struct AheadRuns(HashMap<IconGeneration, Run>);

impl AheadRuns {
    /// The view of `generation` asked for a thumbnail at `px`, or told it shows them at `px`.
    pub(super) fn asked(&mut self, generation: IconGeneration, px: u32) {
        let asked = &mut self.0.entry(generation).or_default().asked;
        if !asked.contains(&px) {
            asked.push(px);
        }
    }

    /// The view of `generation` has painted; `on`: whether thumbnails are made ahead at all; `shown` and `files`:
    /// the files the list shows (`files` is read only when there is something to make). A paint that asked for no
    /// thumbnail and told no size (no file or folder of this computer in view) keeps the sizes of the paint before.
    pub(super) fn step(
        &mut self,
        generation: IconGeneration,
        on: bool,
        shown: ShownFiles,
        files: impl FnOnce() -> Vec<AheadFile>,
    ) -> AheadStep {
        let Some(run) = self.0.get_mut(&generation) else { return AheadStep::default() };
        let asked = std::mem::take(&mut run.asked);
        run.shown = asked.iter().copied().max().or(run.shown);
        if !on {
            run.sent = None;
            return AheadStep { make: Vec::new(), stop: std::mem::take(&mut run.made) };
        }
        let (start, stop) = run.take_sizes(asked);
        AheadStep { make: run.make(&start, shown, files), stop }
    }

    /// The size the view of `generation` shows thumbnails at (its largest); `None` while it has shown none.
    pub(super) fn shown(&self, generation: IconGeneration) -> Option<u32> {
        self.0.get(&generation)?.shown
    }

    /// The folder of `generation` is no longer shown.
    pub(super) fn forget(&mut self, generation: IconGeneration) {
        self.0.remove(&generation);
    }
}
