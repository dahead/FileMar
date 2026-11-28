//! Throwing files away in the platformer view: they only ever go to the system trash (undoable), never are deleted
//! for good. Before that, a worker measures them, a folder counting as all the files in it: more than
//! [`ASK_FILES`] files or [`ASK_BYTES`] bytes are asked about first, and where the trash cannot take them (no trash
//! on that drive, or more than it holds) nothing happens and the view says to use the classic view instead.

use filemar_fs::control::Control;
use std::path::{Path, PathBuf};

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

/// Counts the files (a link as one, folders by their contents) and bytes of `paths`; stops early once they are
/// more than the limits and more than `room` bytes, as nothing more changes the answer then.
pub fn measure(paths: &[PathBuf], room: u64, control: &Control) -> Measured {
    let mut m = Measured { complete: true, ..Default::default() };
    let enough = |m: &Measured| m.files > ASK_FILES && m.bytes > ASK_BYTES.max(room);
    let mut stack: Vec<PathBuf> = paths.to_vec();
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

/// The least room the trash has for `paths` (`None`: one of them cannot go to the trash at all), from `room_of`
/// (the platform's answer for one path).
pub fn room(paths: &[PathBuf], room_of: impl Fn(&Path) -> Option<u64>) -> Option<u64> {
    paths.iter().try_fold(u64::MAX, |least, p| room_of(p).map(|r| r.min(least)))
}
