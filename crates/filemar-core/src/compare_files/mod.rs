//! Compare files: one engine for comparing two files and for finding duplicates among many. Files are grouped by
//! size first: a file with a size of its own is unique without being read, and paths that lead to one file (hard
//! links) count once. A size group of exactly two is compared byte by byte in large blocks, stopping at the first
//! difference (never slower than hashing: nothing more is read and no hash is computed for the second file); the
//! first file's BLAKE3 hash comes from the same pass. Larger groups hash the first 64 KiB of each file, then the
//! whole of the files still alike with BLAKE3 (cryptographic, so equal hashes need no byte confirmation). No random
//! block checks: they prove nothing and cost seeks. The work checks its [`Control`] between blocks.

mod read;
#[cfg(test)]
mod tests;

use crate::control::Control;
use crate::file_ops::{Files, OpError, Progress};
use read::{Pair, compare_pair, hash_file};
use std::collections::HashMap;
use std::path::PathBuf;

/// Bytes hashed of each file before the whole file is (groups of three or more).
pub const PREFIX: u64 = 64 << 10;

/// A BLAKE3 hash.
pub type Hash = [u8; 32];

/// One compared file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub size: u64,
    /// Its BLAKE3 hash where it was computed (duplicates; files of a size group that had to be hashed).
    pub hash: Option<Hash>,
}

/// Files with the same contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub hash: Hash,
    pub size: u64,
    /// Indices into [`CompareResult::files`], in the order they were given.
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
    pub files: Vec<File>,
    /// Duplicate groups, largest files first.
    pub groups: Vec<Group>,
    /// Files without a duplicate, in the order they were given.
    pub unique: Vec<u32>,
    /// Files that could not be read (with [`CompareResult::errors`]).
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

/// Compares `paths` (regular files). `files` tells which paths lead to one file. Progress counts the bytes that
/// have to be read and the files.
pub fn compare(paths: &[PathBuf], files: &dyn Files, control: &Control, progress: &Progress) -> CompareResult {
    let mut result = CompareResult::default();
    // One entry per distinct file: its index and the indices of other paths to it.
    let mut distinct: Vec<(u32, Vec<u32>)> = Vec::with_capacity(paths.len());
    let mut by_identity: HashMap<crate::file_ops::FileIdentity, usize> = HashMap::new();
    for (i, path) in paths.iter().enumerate() {
        let i = i as u32;
        let size = match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => meta.len(),
            Ok(_) => {
                result.fail(i, path, crate::i18n::t("common.not_regular_file"));
                0
            }
            Err(e) => {
                result.fail(i, path, &e.to_string());
                0
            }
        };
        result.files.push(File { path: path.clone(), size, hash: None });
        if result.failed.last() == Some(&i) {
            continue;
        }
        match files.identity(path).map(|id| by_identity.entry(id)) {
            Some(std::collections::hash_map::Entry::Occupied(e)) => distinct[*e.get()].1.push(i),
            Some(std::collections::hash_map::Entry::Vacant(e)) => {
                e.insert(distinct.len());
                distinct.push((i, Vec::new()));
            }
            None => distinct.push((i, Vec::new())),
        }
    }
    // Size groups in the order of their first file.
    let mut sizes: Vec<(u64, Vec<usize>)> = Vec::new();
    let mut size_slot = HashMap::new();
    for (d, &(i, _)) in distinct.iter().enumerate() {
        let size = result.files[i as usize].size;
        let slot = *size_slot.entry(size).or_insert_with(|| {
            sizes.push((size, Vec::new()));
            sizes.len() - 1
        });
        sizes[slot].1.push(d);
    }
    let to_read: u64 = sizes.iter().filter(|(_, g)| g.len() > 1).map(|(size, g)| size * g.len() as u64).sum();
    progress.set_totals(to_read, paths.len() as u64);
    progress.set_phase(crate::file_ops::Phase::Running);

    // Each distinct file ends up unique, failed, or in a group keyed by its hash.
    let mut found: Vec<(Hash, u64, Vec<usize>)> = Vec::new();
    let mut unique: Vec<usize> = Vec::new();
    for (size, group) in sizes {
        if result.cancelled {
            break;
        }
        let n = group.len() as u64;
        if n > 1 {
            // Bytes a group did not have to read (a difference found early) count as done.
            let start = progress.snapshot().done_bytes;
            result.split(paths, &distinct, size, group, &mut found, &mut unique, control, progress);
            let read = progress.snapshot().done_bytes - start;
            progress.add_bytes((size * n).saturating_sub(read));
        } else {
            unique.extend(group);
        }
        progress.add_items(n);
    }
    result.finish(&distinct, found, unique, paths.len());
    result
}

impl CompareResult {
    fn fail(&mut self, i: u32, path: &std::path::Path, message: &str) {
        self.failed.push(i);
        self.errors.push(OpError { path: path.to_path_buf(), message: message.to_owned() });
    }

    /// Sorts the distinct files `group` (all of `size`) into duplicate groups and unique files.
    #[allow(clippy::too_many_arguments)]
    fn split(
        &mut self,
        paths: &[PathBuf],
        distinct: &[(u32, Vec<u32>)],
        size: u64,
        group: Vec<usize>,
        found: &mut Vec<(Hash, u64, Vec<usize>)>,
        unique: &mut Vec<usize>,
        control: &Control,
        progress: &Progress,
    ) {
        let path = |d: usize| paths[distinct[d].0 as usize].as_path();
        if let [a, b] = group[..] {
            match compare_pair(path(a), path(b), size, control, progress) {
                Ok(Pair::Same(hash)) => found.push((hash, size, vec![a, b])),
                Ok(Pair::DifferentAt(at)) => {
                    self.pairing.get_or_insert(Pairing::DifferentAt(at));
                    unique.extend([a, b]);
                }
                Ok(Pair::Cancelled) => self.cancelled = true,
                Err((which, e)) => {
                    let (bad, good) = if which == 0 { (a, b) } else { (b, a) };
                    self.fail(distinct[bad].0, path(bad), &e.to_string());
                    unique.push(good);
                }
            }
            return;
        }
        // Three or more: the first 64 KiB of each, then the whole of the files still alike.
        let small = size <= PREFIX;
        let mut by_prefix: Vec<(Hash, Vec<usize>)> = Vec::new();
        for &d in &group {
            match hash_file(path(d), PREFIX.min(size), 0, control, progress) {
                Ok(Some(hash)) => match by_prefix.iter_mut().find(|(h, _)| *h == hash) {
                    Some((_, members)) => members.push(d),
                    None => by_prefix.push((hash, vec![d])),
                },
                Ok(None) => {
                    self.cancelled = true;
                    return;
                }
                Err(e) => self.fail(distinct[d].0, path(d), &e.to_string()),
            }
        }
        for (hash, members) in by_prefix {
            match members.len() {
                1 => unique.extend(members),
                _ if small => found.push((hash, size, members)),
                2 => self.split(paths, distinct, size, members, found, unique, control, progress),
                _ => {
                    let mut by_hash: Vec<(Hash, Vec<usize>)> = Vec::new();
                    for d in members {
                        // The first 64 KiB were counted by the first pass.
                        match hash_file(path(d), size, PREFIX, control, progress) {
                            Ok(Some(hash)) => match by_hash.iter_mut().find(|(h, _)| *h == hash) {
                                Some((_, same)) => same.push(d),
                                None => by_hash.push((hash, vec![d])),
                            },
                            Ok(None) => {
                                self.cancelled = true;
                                return;
                            }
                            Err(e) => self.fail(distinct[d].0, path(d), &e.to_string()),
                        }
                    }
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

    /// Turns distinct files back into paths (other paths to a file stand with it) and orders the groups.
    fn finish(
        &mut self,
        distinct: &[(u32, Vec<u32>)],
        found: Vec<(Hash, u64, Vec<usize>)>,
        unique: Vec<usize>,
        given: usize,
    ) {
        let expand = |members: &[usize]| -> Vec<u32> {
            let mut out: Vec<u32> = members
                .iter()
                .flat_map(|&d| std::iter::once(distinct[d].0).chain(distinct[d].1.iter().copied()))
                .collect();
            out.sort_unstable();
            out
        };
        let mut groups: Vec<Group> =
            found.into_iter().map(|(hash, size, members)| Group { hash, size, files: expand(&members) }).collect();
        groups.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.files[0].cmp(&b.files[0])));
        for g in &groups {
            for &i in &g.files {
                self.files[i as usize].hash = Some(g.hash);
            }
        }
        self.groups = groups;
        // Other paths to a unique file (hard links) stand with it: one file, counted once.
        self.unique = expand(&unique);
        self.failed.sort_unstable();
        let two = given == 2 && self.failed.is_empty() && !self.cancelled;
        self.pairing = match (&self.groups[..], self.pairing) {
            _ if !two => None,
            ([_], _) => Some(Pairing::Identical),
            (_, Some(p)) => Some(p),
            // Two paths to one file.
            _ if distinct.len() == 1 => Some(Pairing::Identical),
            _ => Some(Pairing::DifferentSizes),
        };
    }
}
