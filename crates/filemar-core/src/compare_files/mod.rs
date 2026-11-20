//! Compare files: one engine for comparing two files and for finding duplicates among many, given one by one or
//! found below folders ([`Search`]). Files are grouped by size first: a file with a size of its own is unique without
//! being read, and paths that lead to one file (hard links) count once. A size group of exactly two is compared
//! byte by byte in large blocks, stopping at the first difference (never slower than hashing: nothing more is read
//! and no hash is computed for the second file); the first file's BLAKE3 hash comes from the same pass. Larger
//! groups hash the first 64 KiB of each file, then the whole of the files still alike with BLAKE3 (cryptographic,
//! so equal hashes need no byte confirmation). No random block checks: they prove nothing and cost seeks. The work
//! checks its [`Control`] between blocks. A search of folders keeps only the duplicate groups and counts the rest.

mod collect;
mod current;
mod keep;
mod link;
mod read;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_folders;
#[cfg(test)]
mod tests_link;

use crate::control::Control;
use crate::dir_reader::DirReader;
use crate::file_ops::{Files, OpError, Phase, Progress};
use collect::Candidates;
pub use current::{Presence, current};
pub use keep::{Candidate, Keep, has_copy_mark, kept};
pub use link::{LinkPair, link, unlink};
use read::{Pair, compare_pair, hash_file};
use std::path::{Path, PathBuf};

/// Bytes hashed of each file before the whole file is (groups of three or more).
pub const PREFIX: u64 = 64 << 10;

/// A BLAKE3 hash.
pub type Hash = [u8; 32];

/// What to compare: files given one by one and folders searched with everything below them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search<'a> {
    pub files: &'a [PathBuf],
    pub folders: &'a [PathBuf],
    /// Hidden files below the folders count too.
    pub include_hidden: bool,
}

/// One compared file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub size: u64,
    /// Last modified, seconds since 1970, as read for the comparison.
    pub modified: i64,
    /// Its BLAKE3 hash where it was computed (duplicates; files of a size group that had to be hashed).
    pub hash: Option<Hash>,
}

/// Files with the same contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub hash: Hash,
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

/// Compares what `search` names; `reader` walks the folders, `files` tells which paths lead to one file. Progress
/// counts the files while they are collected, then the bytes that have to be read.
pub fn compare(
    search: &Search<'_>,
    reader: &dyn DirReader,
    files: &dyn Files,
    control: &Control,
    progress: &Progress,
) -> CompareResult {
    let mut result = CompareResult::default();
    progress.set_phase(Phase::Scanning);
    let c = collect::collect(search, reader, files, control, progress, &mut result);
    // Distinct files by size, in the order found within a size.
    let mut order = c.distinct.clone();
    order.sort_by_key(|&e| c.entries[e as usize].size);
    let runs = || order.chunk_by(|&a, &b| c.entries[a as usize].size == c.entries[b as usize].size);
    let to_read: u64 = runs().filter(|r| r.len() > 1).map(|r| c.entries[r[0] as usize].size * r.len() as u64).sum();
    progress.set_totals(to_read, c.distinct.len() as u64);
    progress.set_phase(Phase::Running);

    // Each distinct file ends up unique, failed, or in a group keyed by its hash.
    let mut found: Vec<(Hash, u64, Vec<u32>)> = Vec::new();
    let mut unique: Vec<u32> = Vec::new();
    for run in runs() {
        if result.cancelled {
            break;
        }
        let (size, n) = (c.entries[run[0] as usize].size, run.len() as u64);
        if n > 1 {
            // Bytes a group did not have to read (a difference found early) count as done.
            let start = progress.snapshot().done_bytes;
            result.split(&c, size, run.to_vec(), &mut found, &mut unique, control, progress);
            let read = progress.snapshot().done_bytes - start;
            progress.add_bytes((size * n).saturating_sub(read));
        } else {
            unique.extend_from_slice(run);
        }
        progress.add_items(n);
    }
    result.finish(&c, search, found, unique);
    result
}

impl CompareResult {
    /// Notes a file or folder that could not be read; `given` is its index among the given files.
    fn fail(&mut self, given: Option<u32>, path: &Path, message: &str) {
        self.failed.extend(given);
        self.errors.push(OpError { path: path.to_path_buf(), message: message.to_owned() });
    }

    fn fail_entry(&mut self, c: &Candidates<'_>, e: u32, message: &str) {
        self.fail(c.given_index(e), &c.path(e), message);
    }

    /// Sorts the distinct files `group` (all of `size`) into duplicate groups and unique files.
    #[allow(clippy::too_many_arguments)]
    fn split(
        &mut self,
        c: &Candidates<'_>,
        size: u64,
        group: Vec<u32>,
        found: &mut Vec<(Hash, u64, Vec<u32>)>,
        unique: &mut Vec<u32>,
        control: &Control,
        progress: &Progress,
    ) {
        if let [a, b] = group[..] {
            match compare_pair(&c.path(a), &c.path(b), size, control, progress) {
                Ok(Pair::Same(hash)) => found.push((hash, size, vec![a, b])),
                Ok(Pair::DifferentAt(at)) => {
                    self.pairing.get_or_insert(Pairing::DifferentAt(at));
                    unique.extend([a, b]);
                }
                Ok(Pair::Cancelled) => self.cancelled = true,
                Err((which, e)) => {
                    let (bad, good) = if which == 0 { (a, b) } else { (b, a) };
                    self.fail_entry(c, bad, &e.to_string());
                    unique.push(good);
                }
            }
            return;
        }
        // Three or more: the first 64 KiB of each, then the whole of the files still alike.
        let small = size <= PREFIX;
        let Some(by_prefix) = self.hash_all(c, &group, PREFIX.min(size), 0, control, progress) else { return };
        for (hash, members) in by_prefix {
            match members.len() {
                1 => unique.extend(members),
                _ if small => found.push((hash, size, members)),
                2 => self.split(c, size, members, found, unique, control, progress),
                _ => {
                    // The first 64 KiB were counted by the first pass.
                    let Some(by_hash) = self.hash_all(c, &members, size, PREFIX, control, progress) else { return };
                    for (hash, same) in by_hash {
                        match same.len() {
                            1 => unique.extend(same),
                            _ => found.push((hash, size, same)),
                        }
                    }
                }
            }
        }
    }

    /// The files of `group` by the hash of their first `limit` bytes (`None`: cancelled).
    fn hash_all(
        &mut self,
        c: &Candidates<'_>,
        group: &[u32],
        limit: u64,
        count_from: u64,
        control: &Control,
        progress: &Progress,
    ) -> Option<Vec<(Hash, Vec<u32>)>> {
        let mut by_hash: Vec<(Hash, Vec<u32>)> = Vec::new();
        for &e in group {
            match hash_file(&c.path(e), limit, count_from, control, progress) {
                Ok(Some(hash)) => match by_hash.iter_mut().find(|(h, _)| *h == hash) {
                    Some((_, members)) => members.push(e),
                    None => by_hash.push((hash, vec![e])),
                },
                Ok(None) => {
                    self.cancelled = true;
                    return None;
                }
                Err(err) => self.fail_entry(c, e, &err.to_string()),
            }
        }
        Some(by_hash)
    }

    /// Builds the files and groups from the entries (other names of a file stand with it) and orders the groups.
    fn finish(&mut self, c: &Candidates<'_>, search: &Search<'_>, found: Vec<(Hash, u64, Vec<u32>)>, unique: Vec<u32>) {
        let listed = search.folders.is_empty();
        self.lists_unique = listed;
        let paths = |members: &[u32]| members.iter().map(|&e| c.with_aliases(e).count()).sum::<usize>();
        self.compared = paths(&c.distinct);
        self.unique_count = paths(&unique);
        let mut found = found;
        // Largest first; then in the order given or found.
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.iter().min().cmp(&b.2.iter().min())));
        let file = |e: u32, hash: Option<Hash>| {
            let entry = c.entries[e as usize];
            File { path: c.path(e), size: entry.size, modified: entry.modified, hash }
        };
        if listed {
            // Every given file keeps its index.
            self.files = search
                .files
                .iter()
                .zip(&c.given_entry)
                .map(|(path, e)| match e {
                    Some(e) => file(*e, None),
                    None => File { path: path.clone(), size: 0, modified: 0, hash: None },
                })
                .collect();
            let slot = |e: u32| c.given_index(e).unwrap_or(0);
            let expand = |members: &[u32]| -> Vec<u32> {
                let mut out: Vec<u32> = members.iter().flat_map(|&e| c.with_aliases(e)).map(slot).collect();
                out.sort_unstable();
                out
            };
            for (hash, size, members) in found {
                let files = expand(&members);
                for &i in &files {
                    self.files[i as usize].hash = Some(hash);
                }
                self.groups.push(Group { hash, size, files });
            }
            // Other names of a unique file (hard links) stand with it: one file, counted once.
            self.unique = expand(&unique);
            self.failed.sort_unstable();
        } else {
            for (hash, size, members) in found {
                let mut entries: Vec<u32> = members.iter().flat_map(|&e| c.with_aliases(e)).collect();
                entries.sort_unstable();
                let start = self.files.len() as u32;
                self.files.extend(entries.iter().map(|&e| file(e, Some(hash))));
                self.groups.push(Group { hash, size, files: (start..self.files.len() as u32).collect() });
            }
            self.failed.clear();
        }
        let two = listed && search.files.len() == 2 && self.failed.is_empty() && !self.cancelled;
        self.pairing = match (&self.groups[..], self.pairing) {
            _ if !two => None,
            ([_], _) => Some(Pairing::Identical),
            (_, Some(p)) => Some(p),
            // Two paths to one file.
            _ if c.distinct.len() == 1 => Some(Pairing::Identical),
            _ => Some(Pairing::DifferentSizes),
        };
    }
}
