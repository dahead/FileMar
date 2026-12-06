//! The tar family (`.tar`, `.tar.gz`, `.tar.xz`, `.tar.zst`) and 7z. A compressed tar can only be read from the
//! start, so listing reads every header once (the list caches the index) and extracting streams through the
//! archive again, writing the selected entries. Devices and pipes inside a tar are not shown or extracted.

use super::entry::{ArchiveEntry, Link};
use super::meter::Meter;
use super::write::{DiskLinks, Existing, ExtractError, ExtractResult, Job, record, safe_join, write_from};
use crate::path::{ArchiveFormat, ArchivePath};
use crate::time::Timestamp;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;

/// The files, folders and links of a tar archive, in stream order (`index` = position in the stream). Devices and
/// pipes are left out. `control` is asked before every entry: a compressed tar is read to its end for this.
pub(super) fn entries(
    format: ArchiveFormat,
    archive: &Path,
    control: &crate::control::Control,
) -> io::Result<Vec<ArchiveEntry>> {
    let mut tar = tar::Archive::new(tar_stream(format, archive)?);
    let mut out = Vec::new();
    for (i, entry) in tar.entries()?.enumerate() {
        if control.is_cancelled() {
            return Err(crate::control::Cancelled.into());
        }
        let entry = entry?;
        let header = entry.header();
        let kind = header.entry_type();
        let link = if kind.is_symlink() || kind.is_hard_link() {
            let Some(target) = entry.link_name_bytes() else { continue };
            let target = String::from_utf8_lossy(&target).into_owned();
            // Another name of a file of this archive: its path, like every path here.
            Some(if kind.is_hard_link() {
                Link::Hard(ArchivePath::normalized(&target))
            } else {
                Link::Symbolic(target)
            })
        } else if kind.is_file() || kind.is_dir() || kind.is_contiguous() {
            None
        } else {
            continue;
        };
        let path = ArchivePath::normalized(&String::from_utf8_lossy(&entry.path_bytes()));
        // Unsafe names (`../x`, absolute paths) are neither shown nor extracted.
        if path.is_root() || path.parts().any(|p| p == "..") {
            continue;
        }
        let modified = header.mtime().ok().and_then(|t| i64::try_from(t).ok()).and_then(Timestamp::from_unix);
        let executable = kind.is_file() && header.mode().is_ok_and(|mode| mode & 0o111 != 0);
        let size = if link.is_some() { 0 } else { entry.size() };
        out.push(ArchiveEntry { path, is_dir: kind.is_dir(), size, modified, index: Some(i), executable, link });
    }
    Ok(out)
}

/// Writes the files of `jobs` (by stream position) from the tar archive.
pub(super) fn extract_jobs(
    format: ArchiveFormat,
    archive: &Path,
    jobs: Vec<Job>,
    existing: Existing,
    meter: Meter,
    result: &mut ExtractResult,
) -> io::Result<()> {
    let mut wanted: HashMap<usize, Job> = jobs.into_iter().map(|j| (j.index, j)).collect();
    let mut tar = tar::Archive::new(tar_stream(format, archive)?);
    for (i, entry) in tar.entries()?.enumerate() {
        if wanted.is_empty() {
            break;
        }
        if meter.control.checkpoint().is_err() {
            result.cancelled = true;
            break;
        }
        let mut entry = entry?;
        let Some(job) = wanted.remove(&i) else { continue };
        let written = write_from(&mut entry, &job, existing, meter);
        if !record(result, job.path, written, meter) {
            break;
        }
    }
    Ok(())
}

/// Extracts a whole 7z archive into `root` (an existing, canonical folder).
pub(super) fn extract_7z(archive: &Path, root: &Path, existing: Existing, meter: Meter) -> io::Result<ExtractResult> {
    use sevenz_rust2::EntryDecision::{Continue, Stop};
    let mut reader = sevenz_rust2::ArchiveReader::new(fs::File::open(archive)?, sevenz_rust2::Password::empty())
        .map_err(io::Error::other)?;
    let mut result = ExtractResult::default();
    let mut on_disk = DiskLinks::new(root);
    // `Stop`, not `Ok(false)` of `for_each_entries`: that only skips the block, so every remaining block would still
    // be set up (dictionary and all) after a cancel.
    let outcome = reader.for_each_entries_with_decision(|entry, data| {
        if meter.control.checkpoint().is_err() {
            result.cancelled = true;
            return Ok(Stop);
        }
        let path = ArchivePath::normalized(entry.name());
        let Some(dest) = safe_join(root, path.as_str()).filter(|dest| !path.is_root() && !on_disk.below(dest)) else {
            result.skipped.push(path);
            return Ok(Continue);
        };
        let top = root.join(path.top().unwrap_or_default());
        if !result.created.contains(&top) && top.symlink_metadata().is_err() {
            result.created.push(top);
        }
        if entry.is_directory() {
            if let Err(e) = fs::create_dir_all(&dest) {
                result.errors.push(ExtractError { path, error: e.into() });
            }
            return Ok(Continue);
        }
        let modified = nt_time(entry.last_modified_date().into());
        let job = Job { index: 0, dest, path, modified, executable: false };
        let written = write_from(data, &job, existing, meter);
        if matches!(written, Ok(false)) {
            // The entry's data must still be read for the next one (solid blocks).
            io::copy(data, &mut io::sink())?;
        }
        Ok(if record(&mut result, job.path, written, meter) { Continue } else { Stop })
    });
    if let Err(e) = outcome
        && !result.cancelled
    {
        return Err(io::Error::other(e));
    }
    Ok(result)
}

/// Windows file time (100 ns since 1601) to Unix seconds; 0 stays 0 (no date).
/// The instant of an NT file time (100 ns since 1601); `None` for 0, which 7z writes for "no time".
fn nt_time(t: u64) -> Option<Timestamp> {
    if t == 0 { None } else { Timestamp::from_unix((t / 10_000_000) as i64 - 11_644_473_600) }
}

/// The decompressed tar stream of a tar-family archive.
fn tar_stream(format: ArchiveFormat, archive: &Path) -> io::Result<Box<dyn Read>> {
    let file = BufReader::with_capacity(256 * 1024, File::open(archive)?);
    Ok(match format {
        ArchiveFormat::Tar => Box::new(file),
        ArchiveFormat::TarGz => Box::new(flate2::read::MultiGzDecoder::new(file)),
        ArchiveFormat::TarXz => Box::new(lzma_rust2::XzReader::new(file, true)),
        ArchiveFormat::TarZst => Box::new(ruzstd::decoding::StreamingDecoder::new(file).map_err(io::Error::other)?),
        ArchiveFormat::Zip | ArchiveFormat::SevenZ => {
            return Err(io::Error::other(filemar_i18n::t("archive.not_tar")));
        }
    })
}
