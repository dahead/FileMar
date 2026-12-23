//! The subfolders' houses in the back row: a house is as tall as the logarithm of its entry count (a folder of
//! one entry is a small cottage, one of a thousand the tallest house), and its windows are lit when something in
//! it changed within the last week.

use super::spot::Spot;
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::time::Timestamp;
use std::time::Duration;

/// The width of a house's slot (tiles; the house itself is drawn a little narrower, the rest is the gap).
pub(crate) const HOUSE_W: f32 = 2.5;
/// The lowest house (an empty folder, or one not counted yet) and the tallest (tiles).
pub(crate) const LOW: f32 = 2.5;
pub(crate) const TALL: f32 = 8.5;
/// The entry count of the tallest house: tiles grow by the base 2 logarithm of the count up to it.
const TALL_COUNT: f32 = 1023.0;
/// Windows are lit when the newest change in the folder is at most this old.
pub(crate) const LIT: Duration = Duration::from_secs(7 * 24 * 3600);

/// A subfolder's house.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct House {
    pub item: ItemIx,
    pub hidden: bool,
    /// Its slot.
    pub x0: f32,
    pub x1: f32,
    /// Where the character stands in front of it: the middle of its slot.
    pub spot: Spot,
    /// The height of its own foot, on the terrace behind that spot.
    pub base: f32,
    /// Its row in the list's order (over all parts).
    pub pos: Row,
}

impl House {
    /// The top of its roof while its folder has `entries` entries (`None`: not counted yet).
    pub(crate) fn top(&self, entries: Option<u32>) -> f32 {
        self.base - height(entries)
    }
}

/// The height (tiles) of the house of a folder with `entries` entries (`None`: not counted yet).
fn height(entries: Option<u32>) -> f32 {
    let Some(n) = entries else { return LOW };
    let k = ((n as f32 + 1.0).log2() / (TALL_COUNT + 1.0).log2()).clamp(0.0, 1.0);
    LOW + (TALL - LOW) * k
}

/// Whether the windows of a folder whose newest change is at `newest` (`None`: unknown) are lit at `now`.
pub(crate) fn lit(newest: Option<Timestamp>, now: Timestamp) -> bool {
    newest.and_then(|t| now.since(t)).is_some_and(|age| age <= LIT)
}
