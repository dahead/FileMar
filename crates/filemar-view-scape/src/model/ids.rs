//! The scene's index spaces as types of their own: a block ([`BlockId`], [`BlockId::ROOT`] is the shown folder's
//! platform), a road ([`RoadId`]), a subfolder along a road ([`MemberIx`]), and a run of consecutive entries
//! ([`Span`]). The ids hold for one scene: every build numbers anew.

use std::ops::Range;

/// A block of a scene. The blocks of a platform follow it, and a folder's platform comes before its subfolders'.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BlockId(u32);

impl BlockId {
    /// The shown folder's platform: the first block of every scene.
    pub(crate) const ROOT: BlockId = BlockId(0);

    pub(crate) fn new(index: usize) -> BlockId {
        BlockId(index as u32)
    }

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }

    /// The block `count` blocks after this one.
    pub(crate) fn plus(self, count: u32) -> BlockId {
        BlockId(self.0 + count)
    }

    /// How many blocks this one lies after `first` (none when it lies before it).
    pub(crate) fn since(self, first: BlockId) -> u32 {
        self.0.saturating_sub(first.0)
    }

    /// The blocks from this one up to, not including, `end`.
    pub(crate) fn until(self, end: BlockId) -> impl DoubleEndedIterator<Item = BlockId> + ExactSizeIterator {
        (self.0..end.0.max(self.0)).map(BlockId)
    }
}

/// A road of a scene: the lines from one folder to its subfolders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RoadId(u32);

impl RoadId {
    pub(crate) fn new(index: usize) -> RoadId {
        RoadId(index as u32)
    }

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A subfolder along a road of a scene (in the FSN view: its wire).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MemberIx(u32);

impl MemberIx {
    pub(crate) fn new(index: usize) -> MemberIx {
        MemberIx(index as u32)
    }

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// Consecutive entries of one of a scene's lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    start: u32,
    end: u32,
}

impl Span {
    /// `count` entries from the one at `start`.
    pub(crate) fn new(start: usize, count: usize) -> Span {
        Span { start: start as u32, end: (start + count) as u32 }
    }

    pub(crate) fn range(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
}
