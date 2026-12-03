//! The files to compare: the given ones (one stat and one identity each) and the ones found below the given
//! folders. A folder walk takes sizes, times and link counts from the [`DirReader`], with no stat per file; only a
//! file with several names (hard links) is asked for its identity. Names found by the walk live in one arena, and
//! a path is built only when a file is read or shown. Below a folder, empty files, links, cloud files without their
//! content on the disk and other file systems are left out; hidden items only with
//! [`Search::include_hidden`].

use super::result::{CompareResult, Search, fail};
use crate::control::Control;
use crate::listing::DirReader;
use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ATTR_OFFLINE, ATTR_RECALL_ON_DATA_ACCESS};
use crate::listing::{ATTR_RECALL_ON_OPEN, ItemMeta};
use crate::time::Timestamp;
use crate::transfer::Progress;
use crate::vfs::{FileIdentity, Files};
use std::collections::HashMap;
use std::collections::hash_map::Entry as Slot;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// A walk leaves these files out: links, and cloud files whose reading would download them.
const SKIPPED: u32 = ATTR_LINK | ATTR_OFFLINE | ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN;

/// One file to compare.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    size: u64,
    modified: Option<Timestamp>,
    origin: Origin,
}

impl Entry {
    pub(super) fn size(&self) -> u64 {
        self.size
    }

    pub(super) fn modified(&self) -> Option<Timestamp> {
        self.modified
    }
}

#[derive(Clone, Copy, Debug)]
enum Origin {
    /// The given file of this index.
    Given(u32),
    /// Found by a walk: its folder in [`Candidates::dirs`], its name in the arena.
    Found { dir: u32, name: u32, len: u32 },
}

#[derive(Default)]
pub(super) struct Candidates<'a> {
    given: &'a [PathBuf],
    dirs: Vec<PathBuf>,
    names: Vec<u8>,
    entries: Vec<Entry>,
    /// The entry of each given file (`None`: it could not be read).
    given_entry: Vec<Option<u32>>,
    /// One entry per distinct file, in the order found.
    distinct: Vec<u32>,
    /// Other entries that lead to the file of a distinct entry (hard links).
    aliases: HashMap<u32, Vec<u32>>,
}

impl Candidates<'_> {
    pub(super) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entry of each given file (`None`: it could not be read).
    pub(super) fn given_entry(&self) -> &[Option<u32>] {
        &self.given_entry
    }

    /// One entry per distinct file, in the order found.
    pub(super) fn distinct(&self) -> &[u32] {
        &self.distinct
    }

    pub(super) fn path(&self, e: u32) -> PathBuf {
        match self.entries[e as usize].origin {
            Origin::Given(i) => self.given[i as usize].clone(),
            Origin::Found { dir, name, len } => {
                let bytes = &self.names[name as usize..(name + len) as usize];
                // SAFETY: the bytes are one whole name taken with `as_encoded_bytes` in this process.
                let name = unsafe { OsStr::from_encoded_bytes_unchecked(bytes) };
                self.dirs[dir as usize].join(name)
            }
        }
    }

    /// The given file an entry stands for.
    pub(crate) fn given_index(&self, e: u32) -> Option<u32> {
        match self.entries[e as usize].origin {
            Origin::Given(i) => Some(i),
            Origin::Found { .. } => None,
        }
    }

    /// The paths a distinct entry stands for: itself and its aliases.
    pub(crate) fn with_aliases(&self, e: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::once(e).chain(self.aliases.get(&e).into_iter().flatten().copied())
    }

    fn push(&mut self, entry: Entry, identity: Option<FileIdentity>, seen: &mut HashMap<FileIdentity, u32>) {
        self.entries.push(entry);
        self.register(self.entries.len() as u32 - 1, identity, seen);
    }

    /// Makes the stored entry `e` a distinct file, or an alias of the first entry with its identity.
    fn register(&mut self, e: u32, identity: Option<FileIdentity>, seen: &mut HashMap<FileIdentity, u32>) {
        match identity.map(|id| seen.entry(id)) {
            Some(Slot::Occupied(first)) => self.aliases.entry(*first.get()).or_default().push(e),
            Some(Slot::Vacant(slot)) => {
                slot.insert(e);
                self.distinct.push(e);
            }
            None => self.distinct.push(e),
        }
    }
}

/// Collects what `search` names. Unreadable files and folders go into `result` (given files as failed); a
/// cancelled walk sets [`CompareResult::cancelled`].
pub(super) fn collect<'a>(
    search: &Search<'a>,
    reader: &dyn DirReader,
    files: &dyn Files,
    control: &Control,
    progress: &Progress,
    result: &mut CompareResult,
) -> Candidates<'a> {
    let mut c = Candidates { given: search.files, ..Default::default() };
    let mut seen: HashMap<FileIdentity, u32> = HashMap::new();
    let folders = outermost(search.folders);
    for (i, path) in search.files.iter().enumerate() {
        // A file inside a searched folder is found there.
        if folders.iter().any(|f| path.starts_with(f)) {
            c.given_entry.push(None);
            continue;
        }
        let meta = match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => crate::listing::meta_from_std(&meta),
            Ok(_) => {
                fail(result, Some(i as u32), path, filemar_i18n::t("common.not_regular_file"));
                c.given_entry.push(None);
                continue;
            }
            Err(e) => {
                fail(result, Some(i as u32), path, &e.to_string());
                c.given_entry.push(None);
                continue;
            }
        };
        c.given_entry.push(Some(c.entries.len() as u32));
        let entry = Entry { size: meta.size, modified: meta.modified, origin: Origin::Given(i as u32) };
        c.push(entry, files.identity(path), &mut seen);
        progress.add_totals(0, 1);
    }
    for folder in folders {
        if walk(folder, search.include_hidden, reader, files, control, progress, &mut c, &mut seen, result).is_err() {
            result.cancelled = true;
            break;
        }
    }
    c
}

/// The folders that do not lie inside another given folder (a folder inside another is searched with it).
fn outermost(folders: &[PathBuf]) -> Vec<&Path> {
    let mut out: Vec<&Path> = Vec::with_capacity(folders.len());
    for f in folders {
        if folders.iter().any(|other| other != f && f.starts_with(other)) || out.contains(&f.as_path()) {
            continue;
        }
        out.push(f);
    }
    out
}

/// Walks `root` into `c`.
#[allow(clippy::too_many_arguments, reason = "the recursion carries its whole state as arguments")]
fn walk(
    root: &Path,
    hidden: bool,
    reader: &dyn DirReader,
    files: &dyn Files,
    control: &Control,
    progress: &Progress,
    c: &mut Candidates<'_>,
    seen: &mut HashMap<FileIdentity, u32>,
    result: &mut CompareResult,
) -> Result<(), crate::control::Cancelled> {
    let volumes = reader.volumes(root);
    if volumes.no_sizes {
        // Invented sizes (`/proc`) say nothing about contents.
        return Ok(());
    }
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    // Entries of files with several names, registered once their identity is known.
    let mut linked: Vec<u32> = Vec::new();
    while let Some(dir) = stack.pop() {
        control.checkpoint()?;
        progress.set_current(&dir);
        let d = c.dirs.len() as u32;
        let names = &mut c.names;
        let mut found: Vec<(Entry, u64)> = Vec::new();
        let read = reader.read_dir(&dir, &mut |name, meta: ItemMeta| {
            if !hidden && meta.attrs & ATTR_HIDDEN != 0 {
                return;
            }
            if meta.attrs & ATTR_DIRECTORY != 0 {
                let path = dir.join(name);
                if volumes.enters(reader, &path, meta.attrs) {
                    stack.push(path);
                }
                return;
            }
            if meta.size == 0 || meta.attrs & SKIPPED != 0 {
                return;
            }
            let bytes = name.as_encoded_bytes();
            let origin = Origin::Found { dir: d, name: names.len() as u32, len: bytes.len() as u32 };
            names.extend_from_slice(bytes);
            found.push((Entry { size: meta.size, modified: meta.modified, origin }, meta.hard_link_id));
        });
        if let Err(e) = read {
            fail(result, None, &dir, &e.to_string());
        }
        if found.is_empty() {
            continue;
        }
        c.dirs.push(dir);
        progress.add_totals(0, found.len() as u64);
        for (entry, link) in found {
            if link == 0 {
                c.push(entry, None, seen);
            } else {
                linked.push(c.entries.len() as u32);
                c.entries.push(entry);
            }
        }
    }
    // Files with several names: their identity tells which names lead to one file.
    for e in linked {
        let identity = files.identity(&c.path(e));
        c.register(e, identity, seen);
    }
    Ok(())
}

/// Notes in `result` that the file of entry `e` could not be read.
pub(super) fn fail_entry(result: &mut CompareResult, c: &Candidates<'_>, e: u32, message: &str) {
    fail(result, c.given_index(e), &c.path(e), message);
}
