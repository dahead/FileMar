//! Finding duplicate files: the candidates by size, then by a prefix hash, then by content.

use super::collect::{Candidates, fail_entry};
use super::read::{ContentHash, Hashed, Pair, Side, compare_pair, hash_file};
use super::result::{CompareResult, File, Group, Pairing, Search};
use crate::control::Control;
use crate::listing::DirReader;
use crate::transfer::{Phase, Progress};
use crate::vfs::Files;

/// Bytes hashed of each file before the whole file is (groups of three or more).
pub(crate) const PREFIX: u64 = 64 << 10;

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
    let c = super::collect::collect(search, reader, files, control, progress, &mut result);
    // Distinct files by size, in the order found within a size.
    let mut order = c.distinct().to_vec();
    order.sort_by_key(|&e| c.entries()[e as usize].size());
    let runs = || order.chunk_by(|&a, &b| c.entries()[a as usize].size() == c.entries()[b as usize].size());
    let to_read: u64 = runs().filter(|r| r.len() > 1).map(|r| c.entries()[r[0] as usize].size() * r.len() as u64).sum();
    progress.set_totals(to_read, c.distinct().len() as u64);
    progress.set_phase(Phase::Running);

    // Each distinct file ends up unique, failed, or in a group keyed by its hash.
    let mut found: Vec<(ContentHash, u64, Vec<u32>)> = Vec::new();
    let mut unique: Vec<u32> = Vec::new();
    for run in runs() {
        if result.cancelled {
            break;
        }
        let (size, n) = (c.entries()[run[0] as usize].size(), run.len() as u64);
        if n > 1 {
            // Bytes a group did not have to read (a difference found early) count as done.
            let start = progress.snapshot().done_bytes;
            split(&mut result, &c, size, run, &mut found, &mut unique, control, progress);
            let read = progress.snapshot().done_bytes - start;
            progress.add_bytes((size * n).saturating_sub(read));
        } else {
            unique.extend_from_slice(run);
        }
        progress.add_items(n);
    }
    finish(&mut result, &c, search, found, &unique);
    result
}

/// Sorts the distinct files `group` (all of `size`) into duplicate groups and unique files.
#[allow(clippy::too_many_arguments, reason = "the recursion carries its whole state as arguments")]
fn split(
    result: &mut CompareResult,
    c: &Candidates<'_>,
    size: u64,
    group: &[u32],
    found: &mut Vec<(ContentHash, u64, Vec<u32>)>,
    unique: &mut Vec<u32>,
    control: &Control,
    progress: &Progress,
) {
    if let [a, b] = group[..] {
        match compare_pair(&c.path(a), &c.path(b), size, control, progress) {
            Ok(Pair::Same(hash)) => found.push((hash, size, vec![a, b])),
            Ok(Pair::DifferentAt(at)) => {
                result.pairing.get_or_insert(Pairing::DifferentAt(at));
                unique.extend([a, b]);
            }
            Ok(Pair::Cancelled) => result.cancelled = true,
            Err((side, e)) => {
                let (bad, good) = match side {
                    Side::A => (a, b),
                    Side::B => (b, a),
                };
                fail_entry(result, c, bad, e);
                unique.push(good);
            }
        }
        return;
    }
    // Three or more: the first 64 KiB of each, then the whole of the files still alike.
    let small = size <= PREFIX;
    let Some(by_prefix) = hash_all(result, c, group, PREFIX.min(size), 0, control, progress) else { return };
    for (hash, members) in by_prefix {
        match members.len() {
            1 => unique.extend(members),
            _ if small => found.push((hash, size, members)),
            2 => split(result, c, size, &members, found, unique, control, progress),
            _ => {
                // The first 64 KiB were counted by the first pass.
                let Some(by_hash) = hash_all(result, c, &members, size, PREFIX, control, progress) else { return };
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
    result: &mut CompareResult,
    c: &Candidates<'_>,
    group: &[u32],
    limit: u64,
    count_from: u64,
    control: &Control,
    progress: &Progress,
) -> Option<Vec<(ContentHash, Vec<u32>)>> {
    let mut by_hash: Vec<(ContentHash, Vec<u32>)> = Vec::new();
    for &e in group {
        match hash_file(&c.path(e), limit, count_from, control, progress) {
            Ok(Hashed::Done(hash)) => match by_hash.iter_mut().find(|(h, _)| *h == hash) {
                Some((_, members)) => members.push(e),
                None => by_hash.push((hash, vec![e])),
            },
            Ok(Hashed::Cancelled) => {
                result.cancelled = true;
                return None;
            }
            Err(err) => fail_entry(result, c, e, err),
        }
    }
    Some(by_hash)
}

/// Builds the files and groups from the entries (other names of a file stand with it) and orders the groups.
fn finish(
    result: &mut CompareResult,
    c: &Candidates<'_>,
    search: &Search<'_>,
    found: Vec<(ContentHash, u64, Vec<u32>)>,
    unique: &[u32],
) {
    let listed = search.folders.is_empty();
    result.lists_unique = listed;
    let paths = |members: &[u32]| members.iter().map(|&e| c.with_aliases(e).count()).sum::<usize>();
    result.compared = paths(c.distinct());
    result.unique_count = paths(unique);
    let mut found = found;
    // Largest first; then in the order given or found.
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.iter().min().cmp(&b.2.iter().min())));
    let file = |e: u32, hash: Option<ContentHash>| {
        let entry = c.entries()[e as usize];
        File { path: c.path(e), size: entry.size(), modified: entry.modified(), hash }
    };
    if listed {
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
        let slot = |e: u32| c.given_index(e).unwrap_or(0);
        let expand = |members: &[u32]| -> Vec<u32> {
            let mut out: Vec<u32> = members.iter().flat_map(|&e| c.with_aliases(e)).map(slot).collect();
            out.sort_unstable();
            out
        };
        for (hash, size, members) in found {
            let files = expand(&members);
            for &i in &files {
                result.files[i as usize].hash = Some(hash);
            }
            result.groups.push(Group { hash, size, files });
        }
        // Other names of a unique file (hard links) stand with it: one file, counted once.
        result.unique = expand(unique);
        result.failed.sort_unstable();
    } else {
        for (hash, size, members) in found {
            let mut entries: Vec<u32> = members.iter().flat_map(|&e| c.with_aliases(e)).collect();
            entries.sort_unstable();
            let start = result.files.len() as u32;
            result.files.extend(entries.iter().map(|&e| file(e, Some(hash))));
            result.groups.push(Group { hash, size, files: (start..result.files.len() as u32).collect() });
        }
        result.failed.clear();
    }
    let two = listed && search.files.len() == 2 && result.failed.is_empty() && !result.cancelled;
    result.pairing = match (&result.groups[..], result.pairing) {
        _ if !two => None,
        ([_], _) => Some(Pairing::Identical),
        (_, Some(p)) => Some(p),
        // Two paths to one file.
        _ if c.distinct().len() == 1 => Some(Pairing::Identical),
        _ => Some(Pairing::DifferentSizes),
    };
}
