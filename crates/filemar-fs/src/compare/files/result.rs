//! What a comparison of files is asked and what it found: plain values.

use super::read::ContentHash;
use crate::path::LocalPath;
use crate::time::Timestamp;
use crate::transfer::{OpCause, OpError};
use std::path::{Path, PathBuf};

/// What to compare: files given one by one and folders searched with everything below them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search<'a> {
    pub files: &'a [PathBuf],
    pub folders: &'a [LocalPath],
    /// Hidden files below the folders count too.
    pub include_hidden: bool,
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
    /// Indices into [`CompareResult::files`], in the order they were given or found.
    pub files: Vec<u32>,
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompareResult {
    /// Without folders: every given file, in the given order. With folders: the files of the duplicate groups.
    pub files: Vec<File>,
    /// Duplicate groups, largest files first.
    pub groups: Vec<Group>,
    /// Files without a duplicate, in the order they were given (without folders only).
    pub unique: Vec<u32>,
    /// Files compared (every path, also a file's other names).
    pub compared: usize,
    /// Files without a duplicate (also when they are not listed).
    pub unique_count: usize,
    /// Unique files are listed in [`CompareResult::unique`] (no folder was searched).
    pub lists_unique: bool,
    /// Given files that could not be read (without folders only; [`CompareResult::errors`] has them all).
    pub failed: Vec<u32>,
    pub errors: Vec<OpError>,
    /// Exactly two files were given and both could be read.
    pub pairing: Option<Pairing>,
    pub cancelled: bool,
}

impl CompareResult {
    /// Files in duplicate groups.
    pub fn duplicate_files(&self) -> usize {
        self.groups.iter().map(|g| g.files.len()).sum()
    }
}

/// Notes in `result` a file or folder that could not be read; `given` is its index among the given files.
pub(super) fn fail(result: &mut CompareResult, given: Option<u32>, path: &Path, cause: impl Into<OpCause>) {
    result.failed.extend(given);
    result.errors.push(OpError::new(path.to_path_buf(), cause));
}
