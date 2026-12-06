//! What a comparison of files is asked and what it found: plain values.

use super::read::ContentHash;
use crate::path::LocalPath;
use crate::time::Timestamp;
use crate::transfer::OpError;
use std::path::PathBuf;

/// What to compare: files given one by one and folders searched with everything below them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search<'a> {
    pub files: &'a [PathBuf],
    pub folders: &'a [LocalPath],
    /// Hidden files below the folders count too.
    pub include_hidden: bool,
}

/// Index of a file in [`CompareResult::files`]. With given files only ([`Scope::Given`]) it is also the given
/// file's position in [`Search::files`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIx(u32);

impl FileIx {
    /// From a position in the files (a comparison never holds more than `u32::MAX` files).
    pub const fn from_usize(i: usize) -> Self {
        Self(i as u32)
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

/// One compared file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub size: u64,
    /// Last modified, as read for the comparison.
    pub modified: Option<Timestamp>,
    /// Its BLAKE3 hash where it was computed (duplicates; files of a size group that had to be hashed).
    pub hash: Option<ContentHash>,
}

/// Files with the same contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub hash: ContentHash,
    pub size: u64,
    /// Its files, in the order they were given or found.
    pub files: Vec<FileIx>,
}

/// The answer for exactly two files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairing {
    Identical,
    /// Different from this byte offset on (0-based).
    DifferentAt(u64),
    /// Different sizes: different without being read.
    DifferentSizes,
}

/// What a comparison found beyond the duplicate groups, by what it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Only files given one by one: [`CompareResult::files`] holds every given file, in the given order.
    Given(GivenFiles),
    /// Folders were searched: [`CompareResult::files`] holds only the files of the duplicate groups, and the others
    /// are counted.
    Searched {
        /// Files without a duplicate.
        unique: usize,
    },
}

impl Default for Scope {
    fn default() -> Self {
        Scope::Given(GivenFiles::default())
    }
}

/// The answer for files given one by one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GivenFiles {
    /// Files without a duplicate, in the given order.
    pub unique: Vec<FileIx>,
    /// Files that could not be read ([`CompareResult::errors`] says why).
    pub failed: Vec<FileIx>,
    /// Exactly two files were given and both could be read.
    pub pairing: Option<Pairing>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompareResult {
    pub files: Vec<File>,
    /// Duplicate groups, largest files first.
    pub groups: Vec<Group>,
    /// Files compared (every path, also a file's other names).
    pub compared: usize,
    pub scope: Scope,
    pub errors: Vec<OpError>,
    pub cancelled: bool,
}

impl CompareResult {
    pub fn file(&self, i: FileIx) -> &File {
        &self.files[i.as_usize()]
    }

    /// Files in duplicate groups.
    pub fn duplicate_files(&self) -> usize {
        self.groups.iter().map(|g| g.files.len()).sum()
    }

    /// Files without a duplicate (also when they are not listed).
    pub fn unique_count(&self) -> usize {
        match &self.scope {
            Scope::Given(given) => given.unique.len(),
            Scope::Searched { unique } => *unique,
        }
    }

    /// The listed files without a duplicate (none when folders were searched).
    pub fn unique(&self) -> &[FileIx] {
        match &self.scope {
            Scope::Given(given) => &given.unique,
            Scope::Searched { .. } => &[],
        }
    }

    /// The answer for exactly two given files.
    pub fn pairing(&self) -> Option<Pairing> {
        match &self.scope {
            Scope::Given(given) => given.pairing,
            Scope::Searched { .. } => None,
        }
    }
}
