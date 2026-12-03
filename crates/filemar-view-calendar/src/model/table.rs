//! The table of one calendar scan: every file below the folder (folder, name, size, dates) and the day counts.

use super::days::{Day, DayCache, DayCounts, DaySpan};
use filemar_fs::listing::ItemMeta;
use filemar_fs::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{MAIN_SEPARATOR, PathBuf};

/// Which date of the files the calendar counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum DateKind {
    #[default]
    Modified,
    Created,
    Accessed,
}

impl DateKind {
    pub(crate) const ALL: [DateKind; 3] = [DateKind::Modified, DateKind::Created, DateKind::Accessed];

    pub(super) fn index(self) -> usize {
        self as usize
    }
}

/// The dates of a file, one per [`DateKind`]; a date the file system does not record is the date modified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dates {
    modified: Option<Timestamp>,
    created: Option<Timestamp>,
    accessed: Option<Timestamp>,
}

impl Dates {
    pub(crate) fn new(modified: Option<Timestamp>, created: Option<Timestamp>, accessed: Option<Timestamp>) -> Dates {
        Dates { modified, created: created.or(modified), accessed: accessed.or(modified) }
    }

    /// The dates of an entry read by a `DirReader`.
    pub(crate) fn of_meta(meta: &ItemMeta) -> Dates {
        Dates::new(meta.modified, meta.created, meta.accessed)
    }

    /// The date of `kind`; `None` when not even the date modified is known.
    pub(crate) fn get(self, kind: DateKind) -> Option<Timestamp> {
        match kind {
            DateKind::Modified => self.modified,
            DateKind::Created => self.created,
            DateKind::Accessed => self.accessed,
        }
    }
}

/// A file of the table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FileRow {
    /// The folder it lies in (0: the root).
    folder: u32,
    name: u32,
    name_len: u32,
    size: u64,
    dates: Dates,
}

impl FileRow {
    /// The folder it lies in (0: the root).
    pub(crate) fn folder(&self) -> u32 {
        self.folder
    }

    pub(crate) fn size(&self) -> u64 {
        self.size
    }

    pub(super) fn dates(&self) -> Dates {
        self.dates
    }

    pub(crate) fn date(&self, kind: DateKind) -> Option<Timestamp> {
        self.dates.get(kind)
    }
}

#[derive(Clone, Copy, Debug)]
struct Folder {
    parent: u32,
    name: u32,
    name_len: u32,
}

/// The files below a folder and their counts per day.
#[derive(Clone, Debug, Default)]
pub(crate) struct Table {
    root: PathBuf,
    /// Folder 0 is the root.
    folders: Vec<Folder>,
    files: Vec<FileRow>,
    names: String,
    /// The names on disk that are not valid Unicode (`names` holds them with replacement characters): files, folders.
    raw_files: HashMap<u32, Box<OsStr>>,
    raw_folders: HashMap<u32, Box<OsStr>>,
    counts: [DayCounts; 3],
    /// Every file counted, and their bytes.
    total_files: u64,
    total_bytes: u64,
    /// Every counted file is kept in `files`.
    complete: bool,
}

impl Table {
    pub(crate) fn root(&self) -> &std::path::Path {
        &self.root
    }

    pub(crate) fn files(&self) -> &[FileRow] {
        &self.files
    }

    /// Folders in the table (folder 0 is the root).
    pub(super) fn folder_count(&self) -> usize {
        self.folders.len()
    }

    /// The folder `folder` lies in.
    pub(super) fn folder_parent(&self, folder: u32) -> u32 {
        self.folders[folder as usize].parent
    }

    /// Every file counted.
    pub(crate) fn total_files(&self) -> u64 {
        self.total_files
    }

    /// The bytes of every file counted.
    pub(crate) fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    /// Every counted file is kept in [`Table::files`].
    pub(crate) fn complete(&self) -> bool {
        self.complete
    }

    /// A table of the items of one folder, all in the root (a server folder, search results): name, size, dates.
    pub(crate) fn flat<'a>(root: PathBuf, items: impl Iterator<Item = (&'a OsStr, u64, Dates)>) -> Table {
        let mut b = Builder::new(root, usize::MAX);
        for (name, size, dates) in items {
            b.file(0, name, size, dates);
        }
        b.finish()
    }

    /// The counts per day of `kind`.
    pub(crate) fn counts(&self, kind: DateKind) -> &DayCounts {
        &self.counts[kind.index()]
    }

    pub(crate) fn name(&self, file: u32) -> &str {
        let f = &self.files[file as usize];
        &self.names[f.name as usize..(f.name + f.name_len) as usize]
    }

    pub(crate) fn os_name(&self, file: u32) -> &OsStr {
        self.raw_files.get(&file).map_or_else(|| OsStr::new(self.name(file)), |raw| raw)
    }

    fn folder_name(&self, folder: u32) -> &str {
        let f = &self.folders[folder as usize];
        &self.names[f.name as usize..(f.name + f.name_len) as usize]
    }

    /// The name of `folder` on disk.
    pub(super) fn folder_os_name(&self, folder: u32) -> &OsStr {
        self.raw_folders.get(&folder).map_or_else(|| OsStr::new(self.folder_name(folder)), |raw| raw)
    }

    /// The path of `folder`.
    pub(crate) fn folder_path(&self, folder: u32) -> PathBuf {
        let mut parts = Vec::new();
        let mut i = folder;
        while i != 0 {
            parts.push(self.folder_os_name(i));
            i = self.folders[i as usize].parent;
        }
        let mut path = self.root.clone();
        path.extend(parts.iter().rev());
        path
    }

    /// The path of `file`.
    pub(crate) fn path(&self, file: u32) -> PathBuf {
        let mut path = self.folder_path(self.files[file as usize].folder);
        path.push(self.os_name(file));
        path
    }

    /// Writes `folder`'s path below the root into `out` ("photos/2026"; empty for the root).
    pub(crate) fn folder_below_root(&self, folder: u32, out: &mut String) {
        out.clear();
        let mut parts = Vec::new();
        let mut i = folder;
        while i != 0 {
            parts.push(self.folder_name(i));
            i = self.folders[i as usize].parent;
        }
        for (k, part) in parts.iter().rev().enumerate() {
            if k > 0 {
                out.push(MAIN_SEPARATOR);
            }
            out.push_str(part);
        }
    }

    /// The files whose date of `kind` lies in `span`, newest first.
    pub(crate) fn files_in(&self, kind: DateKind, span: DaySpan, out: &mut Vec<u32>) {
        out.clear();
        let within = |(_, f): &(usize, &FileRow)| span.contains(f.date(kind));
        out.extend(self.files.iter().enumerate().filter(within).map(|(i, _)| i as u32));
        out.sort_unstable_by(|&a, &b| self.files[b as usize].date(kind).cmp(&self.files[a as usize].date(kind)));
    }
}

/// Builds a [`Table`]: folders and files are added as a walk finds them.
pub(crate) struct Builder {
    table: Table,
    days: [HashMap<Day, (u32, u64)>; 3],
    cache: DayCache,
    /// Files kept at most.
    keep: usize,
}

impl Builder {
    pub(crate) fn new(root: PathBuf, keep: usize) -> Builder {
        let mut table = Table { root, complete: true, ..Table::default() };
        table.folders.push(Folder { parent: 0, name: 0, name_len: 0 });
        Builder { table, days: Default::default(), cache: DayCache::default(), keep }
    }

    /// Puts `name` into the arena; returns where, and the name on disk where it is not valid Unicode.
    fn intern(&mut self, name: &OsStr) -> (u32, u32, Option<Box<OsStr>>) {
        let at = self.table.names.len() as u32;
        let raw = match name.to_str() {
            Some(s) => {
                self.table.names.push_str(s);
                None
            }
            None => {
                self.table.names.push_str(&name.to_string_lossy());
                Some(name.into())
            }
        };
        (at, self.table.names.len() as u32 - at, raw)
    }

    /// Adds the folder `name` inside `parent`; returns its index.
    pub(crate) fn folder(&mut self, parent: u32, name: &OsStr) -> u32 {
        let (at, len, raw) = self.intern(name);
        let index = self.table.folders.len() as u32;
        self.table.folders.push(Folder { parent, name: at, name_len: len });
        if let Some(raw) = raw {
            self.table.raw_folders.insert(index, raw);
        }
        index
    }

    /// Counts a file in `folder` and keeps it while the table has room.
    pub(crate) fn file(&mut self, folder: u32, name: &OsStr, size: u64, dates: Dates) {
        self.count(size, dates);
        if self.table.files.len() >= self.keep {
            self.table.complete = false;
            return;
        }
        self.keep_file(folder, name, size, dates);
    }

    /// Counts a file without keeping it.
    pub(crate) fn count(&mut self, size: u64, dates: Dates) {
        self.table.total_files += 1;
        self.table.total_bytes += size;
        for (kind, days) in DateKind::ALL.into_iter().zip(&mut self.days) {
            if let Some(date) = dates.get(kind)
                && let Some(day) = self.cache.day(date)
            {
                let entry = days.entry(day).or_default();
                entry.0 = entry.0.saturating_add(1);
                entry.1 += size;
            }
        }
    }

    /// Keeps a file without counting it.
    pub(crate) fn keep_file(&mut self, folder: u32, name: &OsStr, size: u64, dates: Dates) {
        let (at, len, raw) = self.intern(name);
        let index = self.table.files.len() as u32;
        self.table.files.push(FileRow { folder, name: at, name_len: len, size, dates });
        if let Some(raw) = raw {
            self.table.raw_files.insert(index, raw);
        }
    }

    pub(crate) fn finish(mut self) -> Table {
        let [m, c, a] = std::mem::take(&mut self.days);
        self.table.counts = [DayCounts::new(m), DayCounts::new(c), DayCounts::new(a)];
        self.table
    }
}
