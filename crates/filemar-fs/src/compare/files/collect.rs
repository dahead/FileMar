//! The files to compare: the given ones (one stat and one identity each) and the ones found below the given
//! folders. A folder walk takes sizes, times and link counts from the [`DirReader`], with no stat per file; only a
//! file with several names (hard links) is asked for its identity. Names found by the walk live in one arena, and
//! a path is built only when a file is read or shown. Below a folder, empty files, links, cloud files without their
//! content on the disk and other file systems are left out; hidden items only with
//! [`Search::include_hidden`].

use super::result::{FileIx, Search};
use crate::control::Control;
use crate::listing::DirReader;
use crate::listing::{Attr, HardLinkId, ItemMeta};
use crate::path::LocalPath;
use crate::time::Timestamp;
use crate::transfer::{OpCause, OpError, Progress};
use crate::vfs::{FileIdentity, Files};
use std::collections::HashMap;
use std::collections::hash_map::Entry as Slot;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// A walk leaves these files out: links, and cloud files whose reading would download them.
fn skipped(meta: &ItemMeta) -> bool {
    meta.kind.is_link() || meta.attrs.cloud_state().needs_download()
}

/// What a comparison found wrong on its way, before its result is built.
#[derive(Debug, Default)]
pub(super) struct Run {
    pub(super) errors: Vec<OpError>,
    /// Given files that could not be read.
    pub(super) failed: Vec<FileIx>,
    pub(super) cancelled: bool,
    /// Where the first pair of two files read side by side differed.
    pub(super) difference: Option<u64>,
}

impl Run {
    /// Notes a file or folder that could not be read; `given`: the given file it is.
    pub(super) fn fail(&mut self, given: Option<FileIx>, path: &Path, cause: impl Into<OpCause>) {
        self.failed.extend(given);
        self.errors.push(OpError::new(path.to_path_buf(), cause));
    }

    /// Notes that the file of entry `e` could not be read.
    pub(super) fn fail_entry(&mut self, c: &Candidates<'_>, e: EntryIx, error: io::Error) {
        self.fail(c.given_index(e), &c.path(e), error);
    }
}

/// Index of an entry in [`Candidates::entries`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EntryIx(u32);

impl EntryIx {
    fn of_len(entries: &[Entry]) -> EntryIx {
        EntryIx(entries.len() as u32)
    }
}

/// Index of a folder in [`Candidates::dirs`].
#[derive(Clone, Copy, Debug)]
struct DirIx(u32);

/// Where a name lies in [`Candidates::names`].
#[derive(Clone, Copy, Debug)]
struct NameSpan {
    start: u32,
    len: u32,
}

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
    /// The given file at this position (and file index of the result).
    Given(FileIx),
    /// Found by a walk: its folder and its name in the arena.
    Found { dir: DirIx, name: NameSpan },
}

#[derive(Default)]
pub(super) struct Candidates<'a> {
    given: &'a [PathBuf],
    dirs: Vec<LocalPath>,
    names: Vec<u8>,
    entries: Vec<Entry>,
    /// The entry of each given file (`None`: it could not be read).
    given_entry: Vec<Option<EntryIx>>,
    /// One entry per distinct file, in the order found.
    distinct: Vec<EntryIx>,
    /// Other entries that lead to the file of a distinct entry (hard links).
    aliases: HashMap<EntryIx, Vec<EntryIx>>,
}

impl Candidates<'_> {
    pub(super) fn entry(&self, e: EntryIx) -> &Entry {
        &self.entries[e.0 as usize]
    }

    /// The entry of each given file (`None`: it could not be read).
    pub(super) fn given_entry(&self) -> &[Option<EntryIx>] {
        &self.given_entry
    }

    /// One entry per distinct file, in the order found.
    pub(super) fn distinct(&self) -> &[EntryIx] {
        &self.distinct
    }

    pub(super) fn path(&self, e: EntryIx) -> PathBuf {
        match self.entry(e).origin {
            Origin::Given(i) => self.given[i.as_usize()].clone(),
            Origin::Found { dir, name } => {
                let bytes = &self.names[name.start as usize..(name.start + name.len) as usize];
                // SAFETY: the bytes are one whole name taken with `as_encoded_bytes` in this process.
                let name = unsafe { OsStr::from_encoded_bytes_unchecked(bytes) };
                self.dirs[dir.0 as usize].join(name).into_path_buf()
            }
        }
    }

    /// The given file an entry stands for.
    pub(super) fn given_index(&self, e: EntryIx) -> Option<FileIx> {
        match self.entry(e).origin {
            Origin::Given(i) => Some(i),
            Origin::Found { .. } => None,
        }
    }

    /// The paths a distinct entry stands for: itself and its aliases.
    pub(super) fn with_aliases(&self, e: EntryIx) -> impl Iterator<Item = EntryIx> + '_ {
        std::iter::once(e).chain(self.aliases.get(&e).into_iter().flatten().copied())
    }

    fn push(&mut self, entry: Entry, identity: Option<FileIdentity>, seen: &mut HashMap<FileIdentity, EntryIx>) {
        let e = EntryIx::of_len(&self.entries);
        self.entries.push(entry);
        self.register(e, identity, seen);
    }

    /// Makes the stored entry `e` a distinct file, or an alias of the first entry with its identity.
    fn register(&mut self, e: EntryIx, identity: Option<FileIdentity>, seen: &mut HashMap<FileIdentity, EntryIx>) {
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

/// Collects what `search` names. Unreadable files and folders go into `run` (given files as failed); a cancelled
/// walk sets [`Run::cancelled`].
pub(super) fn collect<'a>(
    search: &Search<'a>,
    reader: &dyn DirReader,
    files: &dyn Files,
    control: &Control,
    progress: &Progress,
    run: &mut Run,
) -> Candidates<'a> {
    let mut c = Candidates { given: search.files, ..Default::default() };
    let mut seen: HashMap<FileIdentity, EntryIx> = HashMap::new();
    let folders = outermost(search.folders);
    for (i, path) in search.files.iter().enumerate() {
        let i = FileIx::from_usize(i);
        // A file inside a searched folder is found there.
        if folders.iter().any(|f| path.starts_with(f)) {
            c.given_entry.push(None);
            continue;
        }
        let meta = match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => crate::listing::meta_from_std(&meta),
            Ok(_) => {
                run.fail(Some(i), path, OpCause::NotRegularFile);
                c.given_entry.push(None);
                continue;
            }
            Err(e) => {
                run.fail(Some(i), path, e);
                c.given_entry.push(None);
                continue;
            }
        };
        c.given_entry.push(Some(EntryIx::of_len(&c.entries)));
        let entry = Entry { size: meta.size, modified: meta.modified, origin: Origin::Given(i) };
        c.push(entry, files.identity(path), &mut seen);
        progress.add_totals(0, 1);
    }
    for folder in folders {
        if walk(folder, search.include_hidden, reader, files, control, progress, &mut c, &mut seen, run).is_err() {
            run.cancelled = true;
            break;
        }
    }
    c
}

/// The folders that do not lie inside another given folder (a folder inside another is searched with it).
fn outermost(folders: &[LocalPath]) -> Vec<&LocalPath> {
    let mut out: Vec<&LocalPath> = Vec::with_capacity(folders.len());
    for f in folders {
        if folders.iter().any(|other| other != f && f.starts_with(other)) || out.contains(&f) {
            continue;
        }
        out.push(f);
    }
    out
}

/// Walks `root` into `c`.
#[allow(clippy::too_many_arguments, reason = "the recursion carries its whole state as arguments")]
fn walk(
    root: &LocalPath,
    hidden: bool,
    reader: &dyn DirReader,
    files: &dyn Files,
    control: &Control,
    progress: &Progress,
    c: &mut Candidates<'_>,
    seen: &mut HashMap<FileIdentity, EntryIx>,
    run: &mut Run,
) -> Result<(), crate::control::Cancelled> {
    let volumes = reader.volumes(root);
    if volumes.no_sizes {
        // Invented sizes (`/proc`) say nothing about contents.
        return Ok(());
    }
    let mut stack: Vec<LocalPath> = vec![root.clone()];
    // Entries of files with several names, registered once their identity is known.
    let mut linked: Vec<EntryIx> = Vec::new();
    while let Some(dir) = stack.pop() {
        control.checkpoint()?;
        progress.set_current(&dir);
        let d = DirIx(c.dirs.len() as u32);
        let names = &mut c.names;
        let mut found: Vec<(Entry, Option<HardLinkId>)> = Vec::new();
        let read = reader.read_dir(&dir, &mut |name, meta: ItemMeta| {
            if !hidden && meta.attrs.has(Attr::Hidden) {
                return;
            }
            if meta.kind.is_folder() {
                let path = dir.join(name);
                if volumes.enters(reader, &path, meta.attrs) {
                    stack.push(path);
                }
                return;
            }
            if meta.size == 0 || skipped(&meta) {
                return;
            }
            let bytes = name.as_encoded_bytes();
            let span = NameSpan { start: names.len() as u32, len: bytes.len() as u32 };
            let origin = Origin::Found { dir: d, name: span };
            names.extend_from_slice(bytes);
            found.push((Entry { size: meta.size, modified: meta.modified, origin }, meta.hard_link_id));
        });
        if let Err(e) = read {
            run.fail(None, &dir, e);
        }
        if found.is_empty() {
            continue;
        }
        c.dirs.push(dir);
        progress.add_totals(0, found.len() as u64);
        for (entry, link) in found {
            if link.is_none() {
                c.push(entry, None, seen);
            } else {
                linked.push(EntryIx::of_len(&c.entries));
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
