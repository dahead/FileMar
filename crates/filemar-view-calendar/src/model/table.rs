//! The table of one calendar scan: every file below the folder ([`FileId`]: folder, name, size, dates), the folders
//! they lie in ([`FolderId`]) and the day counts.

use super::counts::{DayCounts, DayTotals};
use super::day_cache::DayCache;
use filemar_fs::day::{Day, DaySpan};
use filemar_fs::listing::{DateKind, ItemMeta, PerDate};
use filemar_fs::time::Timestamp;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{MAIN_SEPARATOR, PathBuf};

/// The dates of a file, one per [`DateKind`]; a date the file system does not record is the date modified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dates(PerDate<Option<Timestamp>>);

impl Dates {
    /// The dates `recorded` gives for each kind.
    pub(crate) fn of(recorded: impl Fn(DateKind) -> Option<Timestamp>) -> Dates {
        let modified = recorded(DateKind::Modified);
        Dates(PerDate::from_fn(|kind| recorded(kind).or(modified)))
    }

    /// The dates of an entry read by a `DirReader`.
    pub(crate) fn of_meta(meta: &ItemMeta) -> Dates {
        Dates::of(|kind| meta.date(kind))
    }

    /// The date of `kind`; `None` when not even the date modified is known.
    pub(crate) fn get(self, kind: DateKind) -> Option<Timestamp> {
        *self.0.get(kind)
    }
}

/// A file of a [`Table`]: its place among the table's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileId(u32);

impl FileId {
    /// The file's place among the table's files, in the order they were added.
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A folder of a [`Table`]: its place among the table's folders, a folder always after the one it lies in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FolderId(u32);

impl FolderId {
    /// The folder the table was read below.
    pub(crate) const ROOT: FolderId = FolderId(0);

    pub(crate) fn is_root(self) -> bool {
        self == FolderId::ROOT
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A name in the table's arena.
#[derive(Clone, Copy, Debug)]
struct NameSpan {
    at: u32,
    len: u32,
}

impl NameSpan {
    fn of(self, names: &str) -> &str {
        &names[self.at as usize..(self.at + self.len) as usize]
    }
}

/// A file of the table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FileRow {
    folder: FolderId,
    name: NameSpan,
    size: u64,
    dates: Dates,
}

impl FileRow {
    /// The folder it lies in.
    pub(crate) fn folder(&self) -> FolderId {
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

/// A folder of the table; the root lies in itself and has no name.
#[derive(Clone, Copy, Debug)]
struct Folder {
    parent: FolderId,
    name: NameSpan,
}

/// A file as a table of one folder's items takes it.
pub(crate) struct FlatFile<'a> {
    pub(crate) name: &'a OsStr,
    pub(crate) size: u64,
    pub(crate) dates: Dates,
}

/// The files below a folder and their counts per day.
#[derive(Clone, Debug, Default)]
pub(crate) struct Table {
    root: PathBuf,
    /// The first folder is the root.
    folders: Vec<Folder>,
    files: Vec<FileRow>,
    names: String,
    /// The names on disk that are not valid Unicode (`names` holds them with replacement characters): files, folders.
    raw_files: HashMap<FileId, Box<OsStr>>,
    raw_folders: HashMap<FolderId, Box<OsStr>>,
    counts: PerDate<DayCounts>,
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

    pub(crate) fn file(&self, file: FileId) -> &FileRow {
        &self.files[file.index()]
    }

    /// The kept files, in the order they were added.
    pub(crate) fn files(&self) -> impl Iterator<Item = (FileId, &FileRow)> {
        self.files.iter().enumerate().map(|(i, f)| (FileId(i as u32), f))
    }

    /// Folders in the table, the root among them.
    pub(super) fn folder_count(&self) -> usize {
        self.folders.len()
    }

    /// The folders below the root, a folder always after the one it lies in.
    pub(super) fn subfolders(&self) -> impl Iterator<Item = FolderId> + use<> {
        (1..self.folders.len() as u32).map(FolderId)
    }

    /// The folder `folder` lies in.
    pub(super) fn folder_parent(&self, folder: FolderId) -> FolderId {
        self.folders[folder.index()].parent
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

    /// A table of the items of one folder, all in the root (a server folder, search results).
    pub(crate) fn flat<'a>(root: PathBuf, items: impl Iterator<Item = FlatFile<'a>>) -> Table {
        let mut b = Builder::new(root, usize::MAX);
        for item in items {
            b.file(FolderId::ROOT, item.name, item.size, item.dates);
        }
        b.finish()
    }

    /// The counts per day of `kind`.
    pub(crate) fn counts(&self, kind: DateKind) -> &DayCounts {
        self.counts.get(kind)
    }

    pub(crate) fn name(&self, file: FileId) -> &str {
        self.file(file).name.of(&self.names)
    }

    pub(crate) fn os_name(&self, file: FileId) -> &OsStr {
        self.raw_files.get(&file).map_or_else(|| OsStr::new(self.name(file)), |raw| raw)
    }

    fn folder_name(&self, folder: FolderId) -> &str {
        self.folders[folder.index()].name.of(&self.names)
    }

    /// The name of `folder` on disk.
    pub(super) fn folder_os_name(&self, folder: FolderId) -> &OsStr {
        self.raw_folders.get(&folder).map_or_else(|| OsStr::new(self.folder_name(folder)), |raw| raw)
    }

    /// `folder` and the folders it lies in, up to the one directly in the root.
    fn up_to_root(&self, folder: FolderId) -> impl Iterator<Item = FolderId> {
        let below_root = |f: FolderId| (!f.is_root()).then_some(f);
        std::iter::successors(below_root(folder), move |&f| below_root(self.folder_parent(f)))
    }

    /// The path of `folder`.
    pub(crate) fn folder_path(&self, folder: FolderId) -> PathBuf {
        let parts: Vec<&OsStr> = self.up_to_root(folder).map(|f| self.folder_os_name(f)).collect();
        let mut path = self.root.clone();
        path.extend(parts.iter().rev());
        path
    }

    /// The path of `file`.
    pub(crate) fn path(&self, file: FileId) -> PathBuf {
        let mut path = self.folder_path(self.file(file).folder);
        path.push(self.os_name(file));
        path
    }

    /// Writes `folder`'s path below the root into `out` ("photos/2026"; empty for the root).
    pub(crate) fn folder_below_root(&self, folder: FolderId, out: &mut String) {
        out.clear();
        let parts: Vec<&str> = self.up_to_root(folder).map(|f| self.folder_name(f)).collect();
        for (k, part) in parts.iter().rev().enumerate() {
            if k > 0 {
                out.push(MAIN_SEPARATOR);
            }
            out.push_str(part);
        }
    }

    /// The files whose date of `kind` lies in `span`, newest first.
    pub(crate) fn files_in(&self, kind: DateKind, span: DaySpan, out: &mut Vec<FileId>) {
        out.clear();
        out.extend(self.files().filter(|(_, f)| span.contains(f.date(kind))).map(|(id, _)| id));
        out.sort_unstable_by_key(|&file| std::cmp::Reverse(self.file(file).date(kind)));
    }
}

/// A name put into the arena: where, and the name on disk where it is not valid Unicode.
struct Interned {
    span: NameSpan,
    raw: Option<Box<OsStr>>,
}

/// Builds a [`Table`]: folders and files are added as a walk finds them.
pub(crate) struct Builder {
    table: Table,
    days: PerDate<HashMap<Day, DayTotals>>,
    cache: DayCache,
    /// Files kept at most.
    keep: usize,
}

impl Builder {
    pub(crate) fn new(root: PathBuf, keep: usize) -> Builder {
        let mut table = Table { root, complete: true, ..Table::default() };
        table.folders.push(Folder { parent: FolderId::ROOT, name: NameSpan { at: 0, len: 0 } });
        Builder { table, days: PerDate::default(), cache: DayCache::default(), keep }
    }

    fn intern(&mut self, name: &OsStr) -> Interned {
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
        Interned { span: NameSpan { at, len: self.table.names.len() as u32 - at }, raw }
    }

    /// Adds the folder `name` inside `parent`.
    pub(crate) fn folder(&mut self, parent: FolderId, name: &OsStr) -> FolderId {
        let Interned { span, raw } = self.intern(name);
        let id = FolderId(self.table.folders.len() as u32);
        self.table.folders.push(Folder { parent, name: span });
        if let Some(raw) = raw {
            self.table.raw_folders.insert(id, raw);
        }
        id
    }

    /// Counts a file in `folder` and keeps it while the table has room.
    pub(crate) fn file(&mut self, folder: FolderId, name: &OsStr, size: u64, dates: Dates) {
        self.count(size, dates);
        if self.table.files.len() >= self.keep {
            self.table.complete = false;
            return;
        }
        self.keep_file(folder, name, size, dates);
    }

    /// Counts a file without keeping it.
    fn count(&mut self, size: u64, dates: Dates) {
        self.table.total_files += 1;
        self.table.total_bytes += size;
        for kind in DateKind::ALL {
            if let Some(date) = dates.get(kind)
                && let Some(day) = self.cache.day(date)
            {
                self.days.get_mut(kind).entry(day).or_default().add_file(size);
            }
        }
    }

    /// Keeps a file without counting it.
    pub(crate) fn keep_file(&mut self, folder: FolderId, name: &OsStr, size: u64, dates: Dates) {
        let Interned { span, raw } = self.intern(name);
        let id = FileId(self.table.files.len() as u32);
        self.table.files.push(FileRow { folder, name: span, size, dates });
        if let Some(raw) = raw {
            self.table.raw_files.insert(id, raw);
        }
    }

    pub(crate) fn finish(mut self) -> Table {
        self.table.counts = std::mem::take(&mut self.days).map(DayCounts::new);
        self.table
    }
}
