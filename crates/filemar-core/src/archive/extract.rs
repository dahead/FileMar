//! Extracting archives. Entries that would land outside the target folder (zip slip: `../x`, absolute
//! paths) are skipped. Without `overwrite`, existing files are kept.

use super::format::ArchiveFormat;
use super::meter::Meter;
use super::{ArchiveEntry, ArchiveIndex, normalize};
use crate::control::Control;
use crate::file_ops::Progress;
use crate::naming::unique_name;
use filetime::FileTime;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractResult {
    /// Top-level paths created in the target folder (for opening, selecting and undo).
    pub created: Vec<PathBuf>,
    pub files: usize,
    /// Files not written because they exist (no overwrite) or point outside the target.
    pub skipped: Vec<String>,
    pub errors: Vec<(String, String)>,
    pub cancelled: bool,
}

/// One file to write: its position in the archive, where it goes, its path inside the archive and its date.
pub(super) struct Job {
    pub index: usize,
    pub dest: PathBuf,
    pub path: String,
    pub modified: i64,
}

/// Extracts `items` (paths inside the archive, files or folders; empty = everything) into `target`.
/// An item `docs/a.txt` lands as `target/a.txt`: items keep their path relative to their parent. A 7z archive is
/// always extracted whole.
pub fn extract(
    archive: &Path,
    items: &[String],
    target: &Path,
    overwrite: bool,
    control: &Control,
) -> io::Result<ExtractResult> {
    extract_with(archive, items, target, overwrite, control, &Progress::default())
}

/// [`extract`], adding the bytes and files written to `progress` (the totals are the caller's).
pub fn extract_with(
    archive: &Path,
    items: &[String],
    target: &Path,
    overwrite: bool,
    control: &Control,
    progress: &Progress,
) -> io::Result<ExtractResult> {
    let meter = Meter { control, progress };
    let name = archive.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let format = ArchiveFormat::from_name(&name).unwrap_or(ArchiveFormat::Zip);
    fs::create_dir_all(target)?;
    // Lexical, not canonicalize (\\?\ and long names on Windows): the created paths go back to the caller.
    let root = std::path::absolute(target)?;
    if format == ArchiveFormat::SevenZ {
        return super::tar::extract_7z(archive, &root, overwrite, meter);
    }
    let index = ArchiveIndex::open_cached(archive)?;
    let mut result = ExtractResult::default();
    let selected: Vec<(&ArchiveEntry, usize)> = if items.is_empty() {
        index.entries.iter().map(|e| (e, 0)).collect()
    } else {
        items
            .iter()
            .flat_map(|item| {
                let item = normalize(item);
                let base = item.rfind('/').map_or(0, |p| p + 1);
                index.subtree(&item).into_iter().map(move |e| (e, base))
            })
            .collect()
    };
    let mut jobs = Vec::new();
    for (entry, base) in selected {
        let relative = &entry.path[base..];
        let Some(dest) = safe_join(&root, relative) else {
            result.skipped.push(entry.path.clone());
            continue;
        };
        let top = root.join(relative.split('/').next().unwrap_or(relative));
        if !result.created.contains(&top) && top.symlink_metadata().is_err() {
            result.created.push(top);
        }
        if entry.is_dir {
            if let Err(e) = fs::create_dir_all(&dest) {
                result.errors.push((entry.path.clone(), e.to_string()));
            }
        } else if let Some(index) = entry.index {
            jobs.push(Job { index, dest, path: entry.path.clone(), modified: entry.modified });
        }
    }
    if format == ArchiveFormat::Zip {
        extract_zip(archive, jobs, overwrite, meter, &mut result)?;
    } else {
        super::tar::extract_jobs(format, archive, jobs, overwrite, meter, &mut result)?;
    }
    Ok(result)
}

fn extract_zip(
    archive: &Path,
    jobs: Vec<Job>,
    overwrite: bool,
    meter: Meter,
    result: &mut ExtractResult,
) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(io::Error::other)?;
    for job in jobs {
        if meter.control.checkpoint().is_err() {
            result.cancelled = true;
            break;
        }
        let written = zip
            .by_index(job.index)
            .map_err(io::Error::other)
            .and_then(|mut entry| write_from(&mut entry, &job.dest, overwrite, job.modified, meter));
        if !result.record(job.path, written, meter) {
            break;
        }
    }
    Ok(())
}

impl ExtractResult {
    /// Records how writing the file at `path` went; false once the work is cancelled.
    pub(super) fn record(&mut self, path: String, written: io::Result<bool>, meter: Meter) -> bool {
        meter.progress.add_items(1);
        match written {
            Ok(true) => self.files += 1,
            Ok(false) => self.skipped.push(path),
            Err(_) if meter.control.is_cancelled() => {
                self.cancelled = true;
                return false;
            }
            Err(e) => self.errors.push((path, e.to_string())),
        }
        true
    }
}

/// Extracts the whole archive into a new folder next to it, named after it (`a`, `a (2)`, ...).
pub fn extract_here(archive: &Path, control: &Control, progress: &Progress) -> io::Result<(PathBuf, ExtractResult)> {
    let parent = archive.parent().ok_or_else(|| io::Error::other("archive has no parent folder"))?;
    let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = match ArchiveFormat::stem(&name) {
        "" => "Archive",
        stem => stem,
    };
    let folder = unique_name(parent, stem, true, "");
    let mut result = extract_with(archive, &[], &folder, false, control, progress)?;
    result.created = vec![folder.clone()];
    Ok((folder, result))
}

/// `root/relative` if it stays inside `root`, else `None`.
pub(super) fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            p if Path::new(p).is_absolute() || p.contains(':') || p.contains('\\') => return None,
            p => out.push(p),
        }
    }
    out.starts_with(root).then_some(out)
}

/// Writes `data` to `dest` (dated `modified` unless 0); `Ok(false)` if the file exists and `overwrite` is off.
/// A partly written file is removed.
pub(super) fn write_from(
    data: &mut dyn Read,
    dest: &Path,
    overwrite: bool,
    modified: i64,
    meter: Meter,
) -> io::Result<bool> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = OpenOptions::new();
    options.write(true);
    if overwrite {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    let mut out = match options.open(dest) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    if let Err(e) = io::copy(&mut meter.reader(data), &mut out) {
        drop(out);
        let _ = fs::remove_file(dest);
        return Err(e);
    }
    drop(out);
    if modified != 0 {
        let _ = filetime::set_file_mtime(dest, FileTime::from_unix_time(modified, 0));
    }
    Ok(true)
}
