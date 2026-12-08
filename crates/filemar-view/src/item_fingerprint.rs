//! Telling a rename from a removal and an addition in a watcher's changes: a rename arrives as one item removed and
//! one added, which look alike in everything but the name.

use filemar_fs::listing::{Applied, FileItem, ItemIx, ItemKind};
use filemar_fs::time::Timestamp;

/// What a renamed item keeps: its time, size and kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemFingerprint {
    time: Option<Timestamp>,
    size: u64,
    kind: ItemKind,
}

impl ItemFingerprint {
    /// The fingerprint of `item` with its modified time.
    pub fn of(item: &FileItem) -> Self {
        Self::with_time(item, item.modified)
    }

    /// The fingerprint of `item` with `time`, the one of its times a view goes by.
    pub fn with_time(item: &FileItem, time: Option<Timestamp>) -> Self {
        Self { time, size: item.size, kind: item.kind() }
    }
}

/// The items a watcher's change really removed and added: without the renamed ones, which were removed under one
/// name and added under another.
pub struct Arrivals {
    gone: Vec<(ItemIx, ItemFingerprint)>,
    came: Vec<(ItemIx, ItemFingerprint)>,
}

impl Arrivals {
    /// From the first `max` removed and added items of `applied`, each with its fingerprint from `print`.
    pub fn of(applied: &Applied, max: usize, print: impl Fn(ItemIx) -> ItemFingerprint) -> Self {
        let prints = |items: &[ItemIx]| items.iter().take(max).map(|&i| (i, print(i))).collect();
        Self { gone: prints(&applied.removed), came: prints(&applied.added) }
    }

    /// The removed items that were not renamed.
    pub fn removed(&self) -> impl Iterator<Item = ItemIx> + '_ {
        Self::unmatched(&self.gone, &self.came)
    }

    /// The added items that are not a renamed one.
    pub fn added(&self) -> impl Iterator<Item = ItemIx> + '_ {
        Self::unmatched(&self.came, &self.gone)
    }

    fn unmatched<'a>(
        items: &'a [(ItemIx, ItemFingerprint)],
        others: &'a [(ItemIx, ItemFingerprint)],
    ) -> impl Iterator<Item = ItemIx> + 'a {
        items.iter().filter(|(_, print)| !others.iter().any(|o| o.1 == *print)).map(|&(item, _)| item)
    }
}
