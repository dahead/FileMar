//! Throwing files away (the platformer view does): they only ever go to the system trash (undoable), never are deleted
//! for good. Before that, a worker measures them, a folder counting as all the files in it: more than
//! [`ASK_FILES`] files or [`ASK_BYTES`] bytes are asked about first, and where the trash cannot take them (no trash
//! on that drive, or more than it holds) nothing happens and the view says to use the classic view instead.

use crate::control::Control;
use crate::path::LocalPath;
use std::path::PathBuf;

/// Above this many files or bytes, throwing away asks first.
pub(crate) const ASK_FILES: u64 = 50;
pub(crate) const ASK_BYTES: u64 = 1 << 30;

/// What the files to throw away come to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measured {
    pub files: u64,
    pub bytes: u64,
    /// Everything was counted (else the counting stopped once the answer was clear and the numbers are lower
    /// bounds).
    pub complete: bool,
}

impl Measured {
    /// Whether to ask before throwing them away.
    pub fn ask(&self) -> bool {
        self.files > ASK_FILES || self.bytes > ASK_BYTES
    }
}

/// How much the system trash takes on a volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrashRoom {
    /// Nothing goes to the trash there (a network or removable drive, a volume without a trash, or one set to delete
    /// at once).
    NoTrash,
    /// No limit is known.
    Unlimited,
    /// The most bytes the trash holds.
    Limited(u64),
}

impl TrashRoom {
    /// Whether `bytes` fit into the trash.
    pub fn takes(self, bytes: u64) -> bool {
        match self {
            TrashRoom::NoTrash => false,
            TrashRoom::Unlimited => true,
            TrashRoom::Limited(most) => bytes <= most,
        }
    }

    /// The room both leave (the trash of two volumes taking one batch).
    fn least(self, other: TrashRoom) -> TrashRoom {
        match (self, other) {
            (TrashRoom::NoTrash, _) | (_, TrashRoom::NoTrash) => TrashRoom::NoTrash,
            (TrashRoom::Unlimited, room) | (room, TrashRoom::Unlimited) => room,
            (TrashRoom::Limited(a), TrashRoom::Limited(b)) => TrashRoom::Limited(a.min(b)),
        }
    }
}

/// Counts the files (a link as one, folders by their contents) and bytes of `paths`; stops early once they are
/// more than the limits and more than `room` takes, as nothing more changes the answer then. What cannot be read (a
/// folder, an entry of one, an item's metadata) is not counted: the numbers are an estimate and may be too low.
pub fn measure(paths: &[LocalPath], room: TrashRoom, control: &Control) -> Measured {
    let mut m = Measured { complete: true, ..Default::default() };
    let enough = |m: &Measured| m.files > ASK_FILES && m.bytes > ASK_BYTES && !room.takes(m.bytes);
    let mut stack: Vec<PathBuf> = paths.iter().map(|p| p.to_path_buf()).collect();
    while let Some(p) = stack.pop() {
        if control.is_cancelled() || enough(&m) {
            m.complete = false;
            break;
        }
        let Ok(meta) = p.symlink_metadata() else { continue };
        if meta.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&p) {
                stack.extend(entries.filter_map(Result::ok).map(|e| e.path()));
            }
        } else {
            m.files += 1;
            if !meta.file_type().is_symlink() {
                m.bytes += meta.len();
            }
        }
    }
    m
}

/// The least room the trash has for `paths` ([`TrashRoom::NoTrash`]: one of them cannot go to the trash at all),
/// from `room_of` (the platform's answer for one path).
pub fn room(paths: &[LocalPath], room_of: impl Fn(&LocalPath) -> TrashRoom) -> TrashRoom {
    let mut least = TrashRoom::Unlimited;
    for p in paths {
        least = least.least(room_of(p));
        if least == TrashRoom::NoTrash {
            break;
        }
    }
    least
}
