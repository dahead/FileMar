//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders, extracting them (also 7z) and compressing into any of them
//! but 7z, also as file operations of the app.
//!
//! A path inside an archive looks like `C:\x\a.zip\sub\dir`: the first component with an archive ending
//! ([`ArchiveFormat::browsable`]) that is an existing file is the archive, the rest is the folder inside it.

mod cache;
mod compress;
mod extract;
mod extract_job;
mod format;
mod meter;
mod source;
mod tar;
mod write_tar;

pub use compress::{DEFAULT_LEVEL, archive_name, compress, compress_job};
pub use extract::{ExtractResult, extract, extract_here, extract_with};
pub use extract_job::{extract_job, extracted_size};
pub use format::ArchiveFormat;
pub use meter::cancelled;

use crate::listing::{ATTR_DIRECTORY, ItemMeta, Listing};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

/// Splits a virtual path into the archive file and the folder inside it (`/`-separated, no leading or
/// trailing `/`). `None` if the path does not lead into an archive.
pub fn split_archive_path(path: &Path) -> Option<(PathBuf, String)> {
    let mut archive = PathBuf::new();
    let mut components = path.components();
    for c in components.by_ref() {
        archive.push(c);
        let is_archive = c.as_os_str().to_str().is_some_and(|s| ArchiveFormat::browsable(s).is_some());
        if is_archive && archive.is_file() {
            let inner: Vec<String> = components.map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            return Some((archive, inner.join("/")));
        }
    }
    None
}

/// What a link entry of an archive (tar, or a ZIP made with links) points to, as the archive says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// A symbolic link with this target text.
    Symbolic(String),
    /// Another name for the file stored at this path of the archive.
    Hard(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// Full path inside the archive, `/`-separated, without trailing `/`.
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Unix seconds (ZIP stores local time).
    pub modified: i64,
    /// Index in the archive; `None` for folders that only exist implicitly through their contents.
    pub index: Option<usize>,
    /// The archive marks the file as executable (Unix mode bits).
    pub executable: bool,
    /// A link, not a file with content (tar).
    pub link: Option<Link>,
}

/// The table of contents of an archive, read once.
pub struct ArchiveIndex {
    pub entries: Vec<ArchiveEntry>,
}

impl ArchiveIndex {
    /// Reads the table of contents. A compressed tar has none: the whole archive is read, and `stop` is asked
    /// between its entries whether to give up (the error is then "Cancelled").
    pub fn open(archive: &Path, stop: &dyn Fn() -> bool) -> io::Result<ArchiveIndex> {
        let name = archive.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let mut entries = match ArchiveFormat::browsable(&name) {
            Some(ArchiveFormat::Zip) | None => zip_entries(archive)?,
            Some(format) => tar::entries(format, archive, stop)?,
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
    fn spelled<'a>(&'a self, path: &'a str, folders_only: bool) -> Option<&'a str> {
        let fits = |e: &&ArchiveEntry| e.is_dir || !folders_only;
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
            typed => self.spelled(typed, true).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, crate::tf!("archive.not_found_archive", typed))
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
            let attrs = if e.is_dir { ATTR_DIRECTORY } else { 0 };
            l.push_str(name, ItemMeta { attrs, size: e.size, modified: e.modified, ..Default::default() });
        }
        Ok(l)
    }

    /// The entry at `path` and, for folders, every entry below it.
    pub fn subtree(&self, path: &str) -> Vec<&ArchiveEntry> {
        let path = normalize(path);
        let Some(path) = self.spelled(&path, false) else { return Vec::new() };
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
        let modified = file.last_modified().map_or(0, |t| dos_to_unix(&t));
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

/// `\` -> `/`, no leading `./` or `/`, no trailing `/`.
fn normalize(name: &str) -> String {
    let name = name.replace('\\', "/");
    name.trim_start_matches("./").trim_matches('/').to_owned()
}

fn dos_to_unix(t: &zip::DateTime) -> i64 {
    use chrono::{Local, NaiveDate, TimeZone};
    NaiveDate::from_ymd_opt(t.year().into(), t.month().into(), t.day().into())
        .and_then(|d| d.and_hms_opt(t.hour().into(), t.minute().into(), t.second().into()))
        .and_then(|dt| Local.from_local_datetime(&dt).earliest())
        .map_or(0, |dt| dt.timestamp())
}

fn unix_to_dos(secs: i64) -> zip::DateTime {
    use chrono::{Datelike, Local, TimeZone, Timelike};
    Local
        .timestamp_opt(secs, 0)
        .single()
        .and_then(|t| {
            zip::DateTime::from_date_and_time(
                t.year().clamp(1980, 2107) as u16,
                t.month() as u8,
                t.day() as u8,
                t.hour() as u8,
                t.minute() as u8,
                t.second() as u8,
            )
            .ok()
        })
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tar_tests.rs"]
mod tar_tests;

#[cfg(test)]
#[path = "write_tests.rs"]
mod write_tests;

#[cfg(test)]
#[path = "extract_tests.rs"]
mod extract_tests;
