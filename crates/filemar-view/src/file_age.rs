//! How long ago a file was changed, as the drawn views show it: a recently changed file glows or lights a window, one
//! untouched for years looks worn.

use filemar_fs::time::Timestamp;
use std::time::Duration;

/// Files changed within this time are recent.
const RECENT: Duration = Duration::from_secs(24 * 3600);
/// Files untouched for longer than this are old.
const OLD: Duration = Duration::from_secs(2 * 365 * 24 * 3600);

/// A file's age by its last change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FileAge {
    Recent,
    /// Neither recent nor old, or the time of the last change is unknown.
    #[default]
    Normal,
    Old,
}

impl FileAge {
    /// The age of a file last changed at `modified` as of `now`. A time after `now` (a clock that runs ahead)
    /// counts as just changed.
    pub fn of(modified: Option<Timestamp>, now: Timestamp) -> FileAge {
        match modified.map(|m| m.age(now)) {
            Some(age) if age < RECENT => FileAge::Recent,
            Some(age) if age > OLD => FileAge::Old,
            _ => FileAge::Normal,
        }
    }
}
