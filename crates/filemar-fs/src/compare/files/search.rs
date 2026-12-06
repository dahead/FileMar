//! Finding duplicate files: the candidates by size, then by a prefix hash, then by content.

use super::collect::{Candidates, EntryIx, Run};
use super::read::{ContentHash, Hashed, Pair, Side, compare_pair, hash_file};
use super::result::{CompareResult, File, FileIx, GivenFiles, Group, Pairing, Scope, Search};
use crate::control::Control;
use crate::listing::DirReader;
use crate::transfer::{Phase, Progress};
use crate::vfs::Files;

/// Bytes hashed of each file before the whole file is (groups of three or more).
pub(crate) const PREFIX: u64 = 64 << 10;

/// Distinct files found to have the same contents (still as entries).
struct Found {
    hash: ContentHash,
    size: u64,
    members: Vec<EntryIx>,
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
    let mut run = Run::default();
    progress.set_phase(Phase::Scanning);
    let c = super::collect::collect(search, reader, files, control, progress, &mut run);
    // Distinct files by size, in the order found within a size.
    let mut order = c.distinct().to_vec();
    let size = |e: EntryIx| c.entry(e).size();
    order.sort_by_key(|&e| size(e));
    let runs = || order.chunk_by(|&a, &b| size(a) == size(b));
    let to_read: u64 = runs().filter(|r| r.len() > 1).map(|r| size(r[0]) * r.len() as u64).sum();
    progress.set_totals(to_read, c.distinct().len() as u64);
    progress.set_phase(Phase::Running);

    // Each distinct file ends up unique, failed, or in a group keyed by its hash.
    let mut found: Vec<Found> = Vec::new();
    let mut unique: Vec<EntryIx> = Vec::new();
    for same_size in runs() {
        if run.cancelled {
            break;
        }
        let (size, n) = (size(same_size[0]), same_size.len() as u64);
        if n > 1 {
            // Bytes a group did not have to read (a difference found early) count as done.
            let start = progress.snapshot().done_bytes;
            let mut sorting =
                Sorting { run: &mut run, c: &c, found: &mut found, unique: &mut unique, control, progress };
            sorting.split(size, same_size);
            let read = progress.snapshot().done_bytes - start;
            progress.add_bytes((size * n).saturating_sub(read));
        } else {
            unique.extend_from_slice(same_size);
        }
        progress.add_items(n);
    }
    finish(run, &c, search, found, &unique)
}

/// Sorts distinct files of one size into duplicate groups and unique files.
struct Sorting<'s, 'c> {
    run: &'s mut Run,
    c: &'s Candidates<'c>,
    found: &'s mut Vec<Found>,
    unique: &'s mut Vec<EntryIx>,
    control: &'s Control,
    progress: &'s Progress,
}

impl Sorting<'_, '_> {
    /// Sorts the distinct files `group` (all of `size`).
    fn split(&mut self, size: u64, group: &[EntryIx]) {
        let c = self.c;
        if let [a, b] = group[..] {
            match compare_pair(&c.path(a), &c.path(b), size, self.control, self.progress) {
                Ok(Pair::Same(hash)) => self.found.push(Found { hash, size, members: vec![a, b] }),
                Ok(Pair::DifferentAt(at)) => {
                    self.run.difference.get_or_insert(at);
                    self.unique.extend([a, b]);
                }
                Ok(Pair::Cancelled) => self.run.cancelled = true,
                Err((side, e)) => {
                    let (bad, good) = match side {
                        Side::A => (a, b),
                        Side::B => (b, a),
                    };
                    self.run.fail_entry(c, bad, e);
                    self.unique.push(good);
                }
            }
            return;
        }
        // Three or more: the first 64 KiB of each, then the whole of the files still alike.
        let small = size <= PREFIX;
        let Some(by_prefix) = self.hash_all(group, PREFIX.min(size), 0) else { return };
        for (hash, members) in by_prefix {
            match members.len() {
                1 => self.unique.extend(members),
                _ if small => self.found.push(Found { hash, size, members }),
                2 => self.split(size, &members),
                _ => {
                    // The first 64 KiB were counted by the first pass.
                    let Some(by_hash) = self.hash_all(&members, size, PREFIX) else { return };
                    for (hash, same) in by_hash {
                        match same.len() {
                            1 => self.unique.extend(same),
                            _ => self.found.push(Found { hash, size, members: same }),
                        }
                    }
                }
            }
        }
    }

    /// The files of `group` by the hash of their first `limit` bytes (`None`: cancelled).
    fn hash_all(&mut self, group: &[EntryIx], limit: u64, count_from: u64) -> Option<Vec<(ContentHash, Vec<EntryIx>)>> {
        let mut by_hash: Vec<(ContentHash, Vec<EntryIx>)> = Vec::new();
        for &e in group {
            match hash_file(&self.c.path(e), limit, count_from, self.control, self.progress) {
                Ok(Hashed::Done(hash)) => match by_hash.iter_mut().find(|(h, _)| *h == hash) {
                    Some((_, members)) => members.push(e),
                    None => by_hash.push((hash, vec![e])),
                },
                Ok(Hashed::Cancelled) => {
                    self.run.cancelled = true;
                    return None;
                }
                Err(err) => self.run.fail_entry(self.c, e, err),
            }
        }
        Some(by_hash)
    }
}

/// Builds the result from the entries (other names of a file stand with it) and orders the groups.
fn finish(
    run: Run,
    c: &Candidates<'_>,
    search: &Search<'_>,
    mut found: Vec<Found>,
    unique: &[EntryIx],
) -> CompareResult {
    let paths = |members: &[EntryIx]| members.iter().map(|&e| c.with_aliases(e).count()).sum::<usize>();
    let mut result = CompareResult {
        compared: paths(c.distinct()),
        errors: run.errors,
        cancelled: run.cancelled,
        ..Default::default()
    };
    // Largest first; then in the order given or found.
    found.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.members.iter().min().cmp(&b.members.iter().min())));
    let file = |e: EntryIx, hash: Option<ContentHash>| {
        let entry = c.entry(e);
        File { path: c.path(e), size: entry.size(), modified: entry.modified(), hash }
    };
    if !search.folders.is_empty() {
        for Found { hash, size, members } in found {
            let mut entries: Vec<EntryIx> = members.iter().flat_map(|&e| c.with_aliases(e)).collect();
            entries.sort_unstable();
            let start = result.files.len();
            result.files.extend(entries.iter().map(|&e| file(e, Some(hash))));
            let files = (start..result.files.len()).map(FileIx::from_usize).collect();
            result.groups.push(Group { hash, size, files });
        }
        result.scope = Scope::Searched { unique: paths(unique) };
        return result;
    }
    // Every given file keeps its index.
    result.files = search
        .files
        .iter()
        .zip(c.given_entry())
        .map(|(path, e)| match e {
            Some(e) => file(*e, None),
            None => File { path: path.clone(), size: 0, modified: None, hash: None },
        })
        .collect();
    // Without folders every entry is a given file.
    let slot = |e: EntryIx| c.given_index(e).unwrap_or_default();
    let expand = |members: &[EntryIx]| -> Vec<FileIx> {
        let mut out: Vec<FileIx> = members.iter().flat_map(|&e| c.with_aliases(e)).map(slot).collect();
        out.sort_unstable();
        out
    };
    for Found { hash, size, members } in found {
        let files = expand(&members);
        for &i in &files {
            result.files[i.as_usize()].hash = Some(hash);
        }
        result.groups.push(Group { hash, size, files });
    }
    let mut failed = run.failed;
    failed.sort_unstable();
    let two = search.files.len() == 2 && failed.is_empty() && !result.cancelled;
    let pairing = match (&result.groups[..], run.difference) {
        _ if !two => None,
        ([_], _) => Some(Pairing::Identical),
        (_, Some(at)) => Some(Pairing::DifferentAt(at)),
        // Two paths to one file.
        _ if c.distinct().len() == 1 => Some(Pairing::Identical),
        _ => Some(Pairing::DifferentSizes),
    };
    // Other names of a unique file (hard links) stand with it: one file, counted once.
    result.scope = Scope::Given(GivenFiles { unique: expand(unique), failed, pairing });
    result
}
