//! The duplicate search, pure logic without host calls (unit-tested): files of the same size ([`walk`]), then the
//! same checksum of their first 64 KiB and of the whole file ([`hash`]), then the same bytes at random places
//! ([`verify`]). Two names of one file (hard links) count once. Each stage reports its progress; the reporter can
//! cancel.

mod hash;
mod os;
pub mod pattern;
mod verify;
mod walk;

use hash::{HEAD, Hashed};
use pattern::Patterns;
use walk::Files;
pub use walk::seconds;

/// What the user set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Smaller files are left out (empty files always).
    pub min_size: u64,
    /// Include hidden files and folders.
    pub hidden: bool,
    /// Names of files and folders to leave out.
    pub skip: Patterns,
}

/// A file found with the same contents as others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    /// Seconds since 1970.
    pub modified: i64,
    /// At the last look its folder was not there (a volume that is not mounted, a share that is away): the file
    /// stays in the result and is neither listed nor counted nor selected until it is back. Not saved.
    pub away: bool,
}

/// Files with the same contents, sorted by path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub size: u64,
    pub files: Vec<Found>,
}

impl Group {
    /// The files that can be reached now.
    pub fn present(&self) -> impl Iterator<Item = &Found> {
        self.files.iter().filter(|f| !f.away)
    }

    /// Whether the group shows: at least two of its files can be reached.
    pub fn listed(&self) -> bool {
        self.present().nth(1).is_some()
    }

    /// The bytes deleting all copies that can be reached but one frees.
    pub fn wasted(&self) -> u64 {
        self.size.saturating_mul(self.present().count().saturating_sub(1) as u64)
    }
}

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Most wasted bytes first.
    pub groups: Vec<Group>,
    /// Files looked at.
    pub files: usize,
    /// Files and folders that could not be read.
    pub unreadable: usize,
}

/// How far a search is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Walking the folders: files found so far.
    Reading { files: usize },
    /// Checksums: bytes read of (at most) `total`.
    Comparing { done: u64, total: u64 },
    /// Byte comparison: groups done.
    Verifying { done: usize, total: usize },
}

/// The reporter cancelled the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

/// Groups of file indices.
type Groups = Vec<Vec<u32>>;

/// Appends the runs of equal keys in `keyed` with two files or more to `out`.
fn push_runs<K: Ord + Copy>(mut keyed: Vec<(K, u32)>, out: &mut Groups) {
    keyed.sort_unstable();
    for run in keyed.chunk_by(|a, b| a.0 == b.0).filter(|r| r.len() > 1) {
        out.push(run.iter().map(|&(_, i)| i).collect());
    }
}

/// Keeps one name of every file that has several (hard links, one file reached by two paths), and the groups of
/// two files or more.
fn drop_links(files: &Files, groups: Groups) -> Groups {
    groups
        .into_iter()
        .filter_map(|mut g| {
            g.sort_unstable_by_key(|&i| (files.entry(i).id, i));
            g.dedup_by(|b, a| files.entry(*a).id.is_some() && files.entry(*a).id == files.entry(*b).id);
            (g.len() > 1).then_some(g)
        })
        .collect()
}

/// Hashes the files of `groups` (`limit` as [`hash::hash_all`]) and splits the groups by checksum. Also returns
/// how many files could not be read.
fn by_checksum(
    files: &mut Files,
    groups: Groups,
    limit: Option<u64>,
    report: &mut dyn FnMut(u64) -> bool,
) -> Result<(Groups, usize), Cancelled> {
    let jobs: Vec<u32> = groups.iter().flatten().copied().collect();
    let hashes: Vec<Option<Hashed>> = hash::hash_all(files, &jobs, limit, report)?;
    let unreadable = hashes.iter().filter(|h| h.is_none()).count();
    let mut out: Groups = Vec::with_capacity(groups.len());
    let mut hashes = hashes.into_iter();
    for group in groups {
        let mut keyed: Vec<(u128, u32)> = Vec::with_capacity(group.len());
        for (&i, h) in group.iter().zip(hashes.by_ref()) {
            if let Some(h) = h {
                if h.id.is_some() {
                    files.set_id(i, h.id);
                }
                keyed.push((h.hash, i));
            }
        }
        push_runs(keyed, &mut out);
    }
    Ok((out, unreadable))
}

/// Finds the files with the same contents below `roots` (folders or files). `seed` picks the compared chunks.
pub fn find(
    roots: &[String],
    o: &Options,
    seed: u64,
    report: &mut dyn FnMut(Stage) -> bool,
) -> Result<Outcome, Cancelled> {
    let mut files = walk::walk(roots, o, report)?;
    let mut unreadable = files.unreadable;
    let mut by_size: Groups = Vec::new();
    let sized = (0..files.entries.len() as u32).map(|i| (files.entry(i).size, i)).filter(|&(s, _)| s > 0);
    push_runs(sized.collect(), &mut by_size);
    let mut groups = drop_links(&files, by_size);
    // The bytes the checksums read at most: the first 64 KiB of every candidate, then the rest of the large ones.
    let size = |files: &Files, g: &Vec<u32>| files.entry(g[0]).size;
    let head_total: u64 = groups.iter().map(|g| size(&files, g).min(HEAD) * g.len() as u64).sum();
    let rest = |files: &Files, groups: &Groups| -> u64 {
        groups.iter().filter(|g| size(files, g) > HEAD).map(|g| size(files, g) * g.len() as u64).sum()
    };
    let total = head_total + rest(&files, &groups);
    let (heads, missing) =
        by_checksum(&mut files, groups, Some(HEAD), &mut |done| report(Stage::Comparing { done, total }))?;
    unreadable += missing;
    groups = drop_links(&files, heads);
    let (small, large): (Groups, Groups) = groups.into_iter().partition(|g| size(&files, g) <= HEAD);
    let total = head_total + rest(&files, &large);
    let (mut whole, missing) =
        by_checksum(&mut files, large, None, &mut |done| report(Stage::Comparing { done: head_total + done, total }))?;
    unreadable += missing;
    whole.extend(small);
    let mut out: Vec<Group> = Vec::with_capacity(whole.len());
    let count = whole.len();
    for (k, group) in whole.into_iter().enumerate() {
        if !report(Stage::Verifying { done: k, total: count }) {
            return Err(Cancelled);
        }
        let size = size(&files, &group);
        let paths: Vec<&str> = group.iter().map(|&i| files.path(i)).collect();
        let (classes, missing) = verify::split(&paths, size, seed);
        unreadable += missing;
        for class in classes {
            let mut found: Vec<Found> = class
                .into_iter()
                .map(|k| Found { path: paths[k].to_owned(), modified: files.entry(group[k]).modified, away: false })
                .collect();
            found.sort_unstable_by(|a, b| a.path.cmp(&b.path));
            out.push(Group { size, files: found });
        }
    }
    out.sort_by(|a, b| b.wasted().cmp(&a.wasted()).then_with(|| a.files[0].path.cmp(&b.files[0].path)));
    Ok(Outcome { groups: out, files: files.entries.len(), unreadable })
}

#[cfg(test)]
mod tests;
