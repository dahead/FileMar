//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders, extracting them (also 7z) and compressing into any of them
//! but 7z, also as jobs of the operations panel.
//!
//! A path inside an archive looks like `C:\x\a.zip\sub\dir`: the first component with an archive ending
//! ([`ArchiveFormat::browsable`]) that is an existing file is the archive, the rest is the folder inside it.

mod cache;
mod compress;
mod extract;
mod extract_job;
mod format;
mod meter;
mod tar;
mod write_tar;

pub use compress::{DEFAULT_LEVEL, archive_name, compress, compress_job};
pub use extract::{ExtractResult, extract, extract_here, extract_with};
pub use extract_job::{extract_job, extracted_size};
pub use format::ArchiveFormat;

use crate::listing::{ATTR_DIRECTORY, ItemMeta, Listing};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader};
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// Full path inside the archive, `/`-separated, without trailing `/`.
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Unix seconds (ZIP stores local time).
    pub modified: i64,
    /// Index in the archive; `None` for folders that only exist implicitly through their contents.
    pub index: Option<usize>,
}

/// The table of contents of an archive, read once.
pub struct ArchiveIndex {
    pub entries: Vec<ArchiveEntry>,
}

impl ArchiveIndex {
    pub fn open(archive: &Path) -> io::Result<ArchiveIndex> {
        let name = archive.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let mut entries = match ArchiveFormat::browsable(&name) {
            Some(ArchiveFormat::Zip) | None => zip_entries(archive)?,
            Some(format) => tar::entries(format, archive)?,
        };
        let mut known: HashMap<String, usize> = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            known.insert(e.path.to_lowercase(), i);
        }
        // Add folders that only exist as prefixes of other entries, dated from their first entry.
        let mut implicit = Vec::new();
        for e in &entries {
            let mut parent = e.path.as_str();
            while let Some(slash) = parent.rfind('/') {
                parent = &parent[..slash];
                if known.contains_key(&parent.to_lowercase()) {
                    break;
                }
                known.insert(parent.to_lowercase(), usize::MAX);
                implicit.push(ArchiveEntry {
                    path: parent.to_owned(),
                    is_dir: true,
                    size: 0,
                    modified: e.modified,
                    index: None,
                });
            }
        }
        entries.extend(implicit);
        Ok(ArchiveIndex { entries })
    }

    /// Entries directly inside `folder` ("" = archive root). Matching is case-insensitive.
    pub fn children(&self, folder: &str) -> io::Result<Vec<&ArchiveEntry>> {
        let folder = normalize(folder).to_lowercase();
        if !folder.is_empty() && !self.entries.iter().any(|e| e.is_dir && e.path.to_lowercase() == folder) {
            return Err(io::Error::new(io::ErrorKind::NotFound, crate::tf!("{} not found in the archive", folder)));
        }
        Ok(self
            .entries
            .iter()
            .filter(|e| {
                let lower = e.path.to_lowercase();
                let rest =
                    if folder.is_empty() { Some(lower.as_str()) } else { lower.strip_prefix(&format!("{folder}/")) };
                rest.is_some_and(|r| !r.is_empty() && !r.contains('/'))
            })
            .collect())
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
        let path = normalize(path).to_lowercase();
        let prefix = format!("{path}/");
        self.entries
            .iter()
            .filter(|e| {
                let lower = e.path.to_lowercase();
                lower == path || lower.starts_with(&prefix)
            })
            .collect()
    }
}

/// The files and folders of a ZIP archive (`index` = position in the central directory).
fn zip_entries(archive: &Path) -> io::Result<Vec<ArchiveEntry>> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(io::Error::other)?;
    let mut entries: Vec<ArchiveEntry> = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).map_err(io::Error::other)?;
        let path = normalize(&file.name().map_err(io::Error::other)?);
        // Unsafe names (`../x`, absolute paths) are neither shown nor extracted (zip slip).
        if path.is_empty() || file.enclosed_name().is_none() {
            continue;
        }
        let modified = file.last_modified().map_or(0, |t| dos_to_unix(&t));
        entries.push(ArchiveEntry { path, is_dir: file.is_dir(), size: file.size(), modified, index: Some(i) });
    }
    Ok(entries)
}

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
