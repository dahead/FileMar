//! Which shown folders have their thumbnails made ahead, and at which sizes ([`AheadRuns`]). A folder's view tells
//! the sizes by asking for the thumbnails of what it shows, or, where only folders are in view, by telling the size
//! a file's thumbnail would have there; after each of its paints the sizes it asked at are compared with the ones
//! the folder's files are made at already ([`AheadRuns::step`]).

use filemar_view::icon::IconGeneration;
use std::collections::HashMap;

/// The sizes of one shown folder.
#[derive(Default)]
struct Run {
    /// The sizes the folder's view asked thumbnails at, or told it shows them at, since its last paint was looked
    /// at.
    asked: Vec<u32>,
    /// The sizes all the folder's thumbnails are made at ahead (waiting or done).
    made: Vec<u32>,
    /// The largest size the last paint that asked for thumbnails asked at.
    shown: Option<u32>,
}

/// What follows from a paint of a folder's view.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct AheadStep {
    /// The sizes to make all the folder's thumbnails at from now on.
    pub(super) start: Vec<u32>,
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

    /// The view of `generation` has painted; `on`: whether thumbnails are made ahead at all. A paint that asked for
    /// no thumbnail and told no size (no file or folder of this computer in view) changes nothing: the sizes of the
    /// paint before stay.
    pub(super) fn step(&mut self, generation: IconGeneration, on: bool) -> AheadStep {
        let Some(run) = self.0.get_mut(&generation) else { return AheadStep::default() };
        let asked = std::mem::take(&mut run.asked);
        run.shown = asked.iter().copied().max().or(run.shown);
        if !on {
            return AheadStep { start: Vec::new(), stop: std::mem::take(&mut run.made) };
        }
        if asked.is_empty() {
            return AheadStep::default();
        }
        let (keep, stop): (Vec<u32>, Vec<u32>) = run.made.iter().partition(|px| asked.contains(px));
        let start: Vec<u32> = asked.into_iter().filter(|px| !keep.contains(px)).collect();
        run.made = keep.into_iter().chain(start.iter().copied()).collect();
        AheadStep { start, stop }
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
