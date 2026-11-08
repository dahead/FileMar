//! The tar family (`.tar`, `.tar.gz`, `.tar.xz`, `.tar.zst`) and 7z. A compressed tar can only be read from the
//! start, so listing reads every header once (the list caches the index) and extracting streams through the
//! archive again, writing the selected entries. Links and devices inside a tar are not shown or extracted.

use super::extract::{ExtractResult, Job, safe_join, write_from};
use super::format::ArchiveFormat;
use super::{ArchiveEntry, normalize};
use crate::control::Control;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

/// The files and folders of a tar archive, in stream order (`index` = position in the stream).
pub(super) fn entries(format: ArchiveFormat, archive: &Path) -> io::Result<Vec<ArchiveEntry>> {
    let mut tar = tar::Archive::new(format.tar_stream(archive)?);
    let mut out = Vec::new();
    for (i, entry) in tar.entries()?.enumerate() {
        let entry = entry?;
        let header = entry.header();
        let kind = header.entry_type();
        if !(kind.is_file() || kind.is_dir() || kind.is_contiguous()) {
            continue;
        }
        let path = normalize(&String::from_utf8_lossy(&entry.path_bytes()));
        // Unsafe names (`../x`, absolute paths) are neither shown nor extracted.
        if path.is_empty() || path.split('/').any(|p| p == "..") {
            continue;
        }
        let modified = header.mtime().map_or(0, |t| t as i64);
        out.push(ArchiveEntry { path, is_dir: kind.is_dir(), size: entry.size(), modified, index: Some(i) });
    }
    Ok(out)
}

/// Writes the files of `jobs` (by stream position) from the tar archive.
pub(super) fn extract_jobs(
    format: ArchiveFormat,
    archive: &Path,
    jobs: Vec<Job>,
    overwrite: bool,
    control: &Control,
    result: &mut ExtractResult,
) -> io::Result<()> {
    let mut wanted: HashMap<usize, Job> = jobs.into_iter().map(|j| (j.index, j)).collect();
    let mut tar = tar::Archive::new(format.tar_stream(archive)?);
    for (i, entry) in tar.entries()?.enumerate() {
        if wanted.is_empty() {
            break;
        }
        if control.checkpoint().is_err() {
            result.cancelled = true;
            break;
        }
        let mut entry = entry?;
        let Some(job) = wanted.remove(&i) else { continue };
        match write_from(&mut entry, &job.dest, overwrite, job.modified) {
            Ok(true) => result.files += 1,
            Ok(false) => result.skipped.push(job.path),
            Err(e) => result.errors.push((job.path, e.to_string())),
        }
    }
    Ok(())
}

/// Extracts a whole 7z archive into `root` (an existing, canonical folder).
pub(super) fn extract_7z(archive: &Path, root: &Path, overwrite: bool, control: &Control) -> io::Result<ExtractResult> {
    let mut reader = sevenz_rust2::ArchiveReader::new(fs::File::open(archive)?, sevenz_rust2::Password::empty())
        .map_err(io::Error::other)?;
    let mut result = ExtractResult::default();
    let outcome = reader.for_each_entries(|entry, data| {
        if control.checkpoint().is_err() {
            result.cancelled = true;
            return Ok(false);
        }
        let path = normalize(entry.name());
        let Some(dest) = safe_join(root, &path).filter(|_| !path.is_empty()) else {
            result.skipped.push(path);
            return Ok(true);
        };
        let top = root.join(path.split('/').next().unwrap_or(&path));
        if !result.created.contains(&top) && top.symlink_metadata().is_err() {
            result.created.push(top);
        }
        if entry.is_directory() {
            if let Err(e) = fs::create_dir_all(&dest) {
                result.errors.push((path, e.to_string()));
            }
            return Ok(true);
        }
        let modified = nt_to_unix(entry.last_modified_date().into());
        match write_from(data, &dest, overwrite, modified) {
            Ok(true) => result.files += 1,
            Ok(false) => {
                // The entry's data must still be read for the next one (solid blocks).
                io::copy(data, &mut io::sink())?;
                result.skipped.push(path);
            }
            Err(e) => result.errors.push((path, e.to_string())),
        }
        Ok(true)
    });
    if let Err(e) = outcome
        && !result.cancelled
    {
        return Err(io::Error::other(e));
    }
    Ok(result)
}

/// Windows file time (100 ns since 1601) to Unix seconds; 0 stays 0 (no date).
fn nt_to_unix(t: u64) -> i64 {
    if t == 0 { 0 } else { (t / 10_000_000) as i64 - 11_644_473_600 }
}
