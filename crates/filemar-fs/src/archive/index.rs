//! The table of contents of an archive, read once: ZIP's central directory, or a whole compressed tar.

use super::entry::{ArchiveEntry, Link};
use super::path::normalize;
use super::tar;
use crate::listing::{ItemKind, ItemMeta, Listing};
use crate::path::ArchiveFormat;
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
    pub fn open(archive: &Path, control: &crate::control::Control) -> io::Result<ArchiveIndex> {
        let name = archive.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let mut entries = match ArchiveFormat::browsable(&name) {
            Some(ArchiveFormat::Zip) | None => zip_entries(archive)?,
            Some(format) => tar::entries(format, archive, control)?,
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
                    path: parent.to_owned(),
                    is_dir: true,
                    modified: e.modified,
                    ..Default::default()
                });
            }
        }
        entries.extend(implicit);
        Ok(ArchiveIndex { entries })
    }

    /// `path` as the archive spells it. Names in an archive differ by case (`Readme` and `README` are two files,
    /// whatever the file system of the archive is), so the exact spelling wins; only a path that matches nothing
    /// that way – typed into the address bar – is taken in another case, if that names one entry only.
    pub(super) fn spelled<'a>(&'a self, path: &'a str, among: Among) -> Option<&'a str> {
        let fits = |e: &&ArchiveEntry| match among {
            Among::Entries => true,
            Among::Folders => e.is_dir,
        };
        if self.entries.iter().filter(fits).any(|e| e.path == path) {
            return Some(path);
        }
        let lower = path.to_lowercase();
        let mut other = self.entries.iter().filter(fits).filter(|e| e.path.to_lowercase() == lower);
        let found = other.next()?;
        // The same folder may be listed twice; two spellings are two folders.
        other.all(|e| e.path == found.path).then_some(found.path.as_str())
    }

    /// Entries directly inside `folder` ("" = archive root).
    pub fn children(&self, folder: &str) -> io::Result<Vec<&ArchiveEntry>> {
        let folder = normalize(folder);
        let folder = match folder.as_str() {
            "" => "",
            typed => self.spelled(typed, Among::Folders).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, filemar_i18n::tf!("archive.not_found_archive", typed))
            })?,
        };
        Ok(self.entries.iter().filter(|e| below(&e.path, folder).is_some_and(|rest| !rest.contains('/'))).collect())
    }

    /// `folder` as a listing for the file list.
    pub fn listing(&self, folder: &str) -> io::Result<Listing> {
        let children = self.children(folder)?;
        let mut l = Listing::with_capacity(children.len());
        for e in children {
            let name = e.path.rsplit('/').next().unwrap_or(&e.path);
            let kind = if e.is_dir { ItemKind::Folder } else { ItemKind::File };
            l.push_str(name, ItemMeta { kind, size: e.size, modified: e.modified, ..Default::default() });
        }
        Ok(l)
    }

    /// The entry at `path` and, for folders, every entry below it.
    pub(crate) fn subtree(&self, path: &str) -> Vec<&ArchiveEntry> {
        let path = normalize(path);
        let Some(path) = self.spelled(&path, Among::Entries) else { return Vec::new() };
        self.entries.iter().filter(|e| e.path == path || below(&e.path, path).is_some()).collect()
    }
}

/// What follows `folder/` in `path` (all of `path` for the root); `None` if `path` is not below `folder`.
fn below<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let rest = if folder.is_empty() { path } else { path.strip_prefix(folder)?.strip_prefix('/')? };
    (!rest.is_empty()).then_some(rest)
}

/// The files and folders of a ZIP archive (`index` = position in the central directory).
fn zip_entries(archive: &Path) -> io::Result<Vec<ArchiveEntry>> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(io::Error::other)?;
    let mut entries: Vec<ArchiveEntry> = Vec::with_capacity(zip.len());
    let mut links = Vec::new();
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).map_err(io::Error::other)?;
        let path = normalize(&file.name().map_err(io::Error::other)?);
        // Unsafe names (`../x`, absolute paths) are neither shown nor extracted (zip slip).
        if path.is_empty() || file.enclosed_name().is_none() {
            continue;
        }
        let modified = file.last_modified().and_then(|t| dos_time(&t));
        let executable = file.unix_mode().is_some_and(|mode| mode & 0o111 != 0) && !file.is_dir();
        if file.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            links.push(entries.len());
        }
        entries.push(ArchiveEntry {
            path,
            is_dir: file.is_dir(),
            size: file.size(),
            modified,
            index: Some(i),
            executable,
            link: None,
        });
    }
    // A symbolic link (Info-ZIP): its content is the target text.
    for at in links {
        let entry = &mut entries[at];
        let Some(i) = entry.index else { continue };
        let mut target = String::new();
        let file = zip.by_index(i).map_err(io::Error::other)?;
        if file.take(MAX_LINK_TARGET).read_to_string(&mut target).is_ok() && !target.is_empty() {
            entry.link = Some(Link::Symbolic(target));
            entry.executable = false;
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
