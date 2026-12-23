//! The subfolders' openings: round pipes in the walls of the tunnels under the ground. Bubbles rise from one when
//! something in its folder changed within the last week.

use super::level::Span;
use super::spot::Spot;
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::time::Timestamp;
use std::time::Duration;

/// The width of an opening's slot (tiles).
pub(crate) const OPENING_W: f32 = 3.0;
/// Bubbles rise while the newest change in the folder is at most this old.
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);

/// A subfolder's opening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Opening {
    pub item: ItemIx,
    pub hidden: bool,
    pub slot: Span,
    /// Where the character stands at it: the middle of its slot on the tunnel's floor.
    pub spot: Spot,
    /// Its row in the list's order (over all parts).
    pub pos: Row,
}

/// Whether bubbles rise at `now` from the opening of a folder whose newest change is at `newest` (`None`: unknown).
pub(crate) fn bubbles(newest: Option<Timestamp>, now: Timestamp) -> bool {
    newest.and_then(|t| now.since(t)).is_some_and(|age| age <= FRESH)
}
