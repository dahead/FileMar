//! The table of contents of an archive, read once: ZIP's central directory, or a whole compressed tar.

use super::entry::{ArchiveEntry, EntryIndex, EntryKind, Link};
use super::tar;
use crate::listing::{ItemKind, ItemMeta, Listing};
use crate::path::{ArchivePath, FolderFormat};
use crate::time::Timestamp;
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

/// Which entries [`ArchiveIndex::spelled`] looks for a path among.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Among {
    Entries,
    Folders,
}

/// The table of contents of an archive, read once.
pub struct ArchiveIndex {
    pub entries: Vec<ArchiveEntry>,
}

impl ArchiveIndex {
    /// Reads the table of contents. A compressed tar has none: the whole archive is read, and `control` is asked
    /// between its entries whether to give up (the error then carries [`Cancelled`](crate::control::Cancelled)).
    pub fn open(archive: &Path, format: FolderFormat, control: &crate::control::Control) -> io::Result<ArchiveIndex> {
        let mut entries = match format {
            FolderFormat::Zip => zip_entries(archive)?,
            FolderFormat::Tar(compression) => tar::entries(compression, archive, control)?,
        };
        // Add folders that only exist as prefixes of other entries, dated from their first entry.
        let mut known: HashSet<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        let mut implicit: Vec<ArchiveEntry> = Vec::new();
        for e in &entries {
            let mut parent = e.path.as_str();
            while let Some(slash) = parent.rfind('/') {
                parent = &parent[..slash];
                if !known.insert(parent) {
                    break;
                }
                implicit.push(ArchiveEntry {
                    path: ArchivePath::normalized(parent),
                    modified: e.modified,
                    kind: EntryKind::Folder,
                });
            }
        }
        entries.extend(implicit);
        Ok(ArchiveIndex { entries })
    }

    /// `path` as the archive spells it. Names in an archive differ by case (`Readme` and `README` are two files,
    /// whatever the file system of the archive is), so the exact spelling wins; only a path that matches nothing
    /// that way – typed into the address bar – is taken in another case, if that names one entry only.
    pub(super) fn spelled<'a>(&'a self, path: &'a ArchivePath, among: Among) -> Option<&'a ArchivePath> {
        let fits = |e: &&ArchiveEntry| match among {
            Among::Entries => true,
            Among::Folders => e.is_folder(),
        };
        if self.entries.iter().filter(fits).any(|e| e.path == *path) {
            return Some(path);
        }
        let lower = path.as_str().to_lowercase();
        let mut other = self.entries.iter().filter(fits).filter(|e| e.path.as_str().to_lowercase() == lower);
        let found = other.next()?;
        // The same folder may be listed twice; two spellings are two folders.
        other.all(|e| e.path == found.path).then_some(&found.path)
    }

    /// `path` is a folder in the archive (stored, or there through the paths of its contents).
    pub fn is_folder(&self, path: &ArchivePath) -> bool {
        self.spelled(path, Among::Folders).is_some()
    }

    /// Entries directly inside `folder`.
    pub fn children(&self, folder: &ArchivePath) -> io::Result<Vec<&ArchiveEntry>> {
        let folder = match folder.is_root() {
            true => folder,
            false => self.spelled(folder, Among::Folders).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, filemar_i18n::tf!("archive.not_found_archive", folder))
            })?,
        };
        Ok(self.entries.iter().filter(|e| e.path.below(folder).is_some_and(|rest| !rest.contains('/'))).collect())
    }

    /// `folder` as a listing for the file list.
    pub fn listing(&self, folder: &ArchivePath) -> io::Result<Listing> {
        let children = self.children(folder)?;
        let mut l = Listing::with_capacity(children.len());
        for e in children {
            let name = e.path.name().unwrap_or_default();
            // A link shows as a file: what it leads to is not looked up inside the archive.
            let kind = if e.is_folder() { ItemKind::Folder } else { ItemKind::File };
            let size = e.file_size().unwrap_or(0);
            l.push_str(name, ItemMeta { kind, size, modified: e.modified, ..Default::default() });
        }
        Ok(l)
    }

    /// The entry at `path` and, for folders, every entry below it.
    pub(crate) fn subtree(&self, path: &ArchivePath) -> Vec<&ArchiveEntry> {
        let Some(path) = self.spelled(path, Among::Entries) else { return Vec::new() };
        self.entries.iter().filter(|e| e.path == *path || e.path.below(path).is_some()).collect()
    }
}

/// The files and folders of a ZIP archive (`index` = position in the central directory).
fn zip_entries(archive: &Path) -> io::Result<Vec<ArchiveEntry>> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(io::Error::other)?;
    let mut entries: Vec<ArchiveEntry> = Vec::with_capacity(zip.len());
    let mut links = Vec::new();
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).map_err(io::Error::other)?;
        let path = ArchivePath::normalized(&file.name().map_err(io::Error::other)?);
        // Unsafe names (`../x`, absolute paths) are neither shown nor extracted (zip slip).
        if path.is_root() || file.enclosed_name().is_none() {
            continue;
        }
        let modified = file.last_modified().and_then(|t| dos_time(&t));
        let kind = if file.is_dir() {
            EntryKind::Folder
        } else {
            if file.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
                links.push(entries.len());
            }
            let executable = file.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
            EntryKind::File { index: EntryIndex(i), size: file.size(), executable }
        };
        entries.push(ArchiveEntry { path, modified, kind });
    }
    // A symbolic link (Info-ZIP): its content is the target text.
    for at in links {
        let entry = &mut entries[at];
        let EntryKind::File { index, .. } = entry.kind else { continue };
        let mut target = String::new();
        let file = zip.by_index(index.0).map_err(io::Error::other)?;
        if file.take(MAX_LINK_TARGET).read_to_string(&mut target).is_ok() && !target.is_empty() {
            entry.kind = EntryKind::Link(Link::Symbolic(target));
        }
    }
    Ok(entries)
}

/// The longest link target read from a ZIP (`PATH_MAX`).
const MAX_LINK_TARGET: u64 = 4096;

/// The instant of a ZIP entry's DOS time, which is local time.
fn dos_time(t: &zip::DateTime) -> Option<Timestamp> {
    use chrono::{Local, NaiveDate, TimeZone};
    NaiveDate::from_ymd_opt(t.year().into(), t.month().into(), t.day().into())
        .and_then(|d| d.and_hms_opt(t.hour().into(), t.minute().into(), t.second().into()))
        .and_then(|dt| Local.from_local_datetime(&dt).earliest())
        .and_then(|dt| Timestamp::from_unix(dt.timestamp()))
}
