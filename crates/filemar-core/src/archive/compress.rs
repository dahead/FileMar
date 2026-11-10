//! Compressing files and folders into a new archive: ZIP, tar, tar.gz, tar.xz or tar.zst, recursive, empty folders
//! kept, symbolic links skipped (their targets may be outside the selection). Levels 0 (store) to 9; tar.zst knows
//! only "store" (0) and "fastest" (every other level), because `ruzstd` implements no other encoder level.

use super::format::ArchiveFormat;
use super::meter::{Meter, cancelled};
use super::unix_to_dos;
use crate::control::Control;
use crate::dir_reader::unix_secs;
use crate::file_ops::scan::totals;
use crate::file_ops::{JobResult, OpOutcome, Phase, Progress};
use crate::naming::split_name;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// The level used when none is given.
pub const DEFAULT_LEVEL: u32 = 6;

/// Name for a new archive of `format` in `dir`: `folder.zip` for one folder, `stem.zip` for one file, otherwise
/// `<current folder>.zip`; "Archive.zip" as fallback; then "name (2).zip", "name (2).tar.gz", ...
pub fn archive_name(dir: &Path, sources: &[PathBuf], format: ArchiveFormat) -> PathBuf {
    let base = match sources {
        [one] => {
            let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            split_name(&name, one.is_dir()).0.to_owned()
        }
        _ => dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    };
    let base = if base.trim().is_empty() { "Archive".to_owned() } else { base };
    // Numbered before the whole ending: "photos (2).tar.gz", not "photos.tar (2).gz".
    let ext = format.extension();
    (1..)
        .map(|n| if n == 1 { dir.join(format!("{base}{ext}")) } else { dir.join(format!("{base} ({n}){ext}")) })
        .find(|p| p.symlink_metadata().is_err())
        .expect("a free name")
}

/// Bytes a tar stream adds per item at most: its header block and the padding of its data to a whole block.
const TAR_ITEM_OVERHEAD: u64 = 1024;

/// Writes `sources` into the new archive `target` (`level` 0–9, `None`: [`DEFAULT_LEVEL`]), reporting bytes read to
/// `progress`. A partial archive is deleted on error or cancellation. 7z cannot be written.
pub fn compress(
    sources: &[PathBuf],
    target: &Path,
    format: ArchiveFormat,
    level: Option<u32>,
    control: &Control,
    progress: &Progress,
) -> io::Result<()> {
    if format == ArchiveFormat::SevenZ {
        return Err(io::Error::new(io::ErrorKind::Unsupported, crate::i18n::t("7z archives cannot be created")));
    }
    let (bytes, items) = sources.iter().map(|s| totals(s, control)).fold((0, 0), |a, t| (a.0 + t.bytes, a.1 + t.items));
    progress.set_totals(bytes, items);
    progress.set_phase(Phase::Running);
    let file = File::options().write(true).create_new(true).open(target)?;
    let level = level.unwrap_or(DEFAULT_LEVEL).min(9);
    let meter = Meter { control, progress };
    let walk = Walk { sources, target, meter };
    let result = match format {
        ArchiveFormat::Zip => write_zip(&walk, file, level),
        _ => super::write_tar::write(format, &walk, file, level, bytes + items * TAR_ITEM_OVERHEAD),
    };
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

/// [`compress`] as the work of a job: the archive is undone by moving it to the trash.
pub fn compress_job(
    sources: &[PathBuf],
    target: &Path,
    format: ArchiveFormat,
    level: Option<u32>,
    control: &Control,
    progress: &Progress,
) -> JobResult {
    let mut outcome = OpOutcome::default();
    match compress(sources, target, format, level, control, progress) {
        Ok(()) => outcome.created.push(target.to_path_buf()),
        Err(_) if control.is_cancelled() => outcome.cancelled = true,
        Err(e) => outcome.error(target, e.to_string()),
    }
    JobResult::created(outcome)
}

/// The items to write and where their progress goes.
pub(super) struct Walk<'a> {
    pub sources: &'a [PathBuf],
    /// The archive itself is never written into itself.
    pub target: &'a Path,
    pub meter: Meter<'a>,
}

/// One item to write: its path on disk, its name in the archive and its metadata.
pub(super) enum Item {
    Dir(String, fs::Metadata),
    File(PathBuf, String, fs::Metadata),
}

impl Walk<'_> {
    /// Visits every folder and file below the sources, depth first in name order.
    pub fn each(&self, mut visit: impl FnMut(Item) -> io::Result<()>) -> io::Result<()> {
        // (path on disk, name in the archive)
        let mut stack: Vec<(PathBuf, String)> = self
            .sources
            .iter()
            .map(|p| (p.clone(), p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
            .collect();
        stack.reverse();
        while let Some((path, name)) = stack.pop() {
            self.meter.control.checkpoint().map_err(|_| cancelled())?;
            if path == self.target {
                continue;
            }
            self.meter.progress.set_current(&path);
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_dir() {
                let mut children: Vec<_> = fs::read_dir(&path)?.filter_map(Result::ok).map(|e| e.file_name()).collect();
                children.sort();
                for child in children.into_iter().rev() {
                    let child_name = format!("{name}/{}", child.to_string_lossy());
                    stack.push((path.join(child), child_name));
                }
                visit(Item::Dir(name, meta))?;
            } else if meta.is_file() {
                visit(Item::File(path, name, meta))?;
            }
            self.meter.progress.add_items(1);
        }
        Ok(())
    }
}

fn write_zip(walk: &Walk, file: File, level: u32) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(BufWriter::new(file));
    let base = match level {
        0 => SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        n => SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(i64::from(n))),
    }
    .large_file(true);
    walk.each(|item| {
        let (Item::Dir(_, meta) | Item::File(_, _, meta)) = &item;
        let options = base.last_modified_time(unix_to_dos(meta.modified().map_or(0, unix_secs)));
        match item {
            Item::Dir(name, _) => zip.add_directory(format!("{name}/"), options).map_err(io::Error::other),
            Item::File(path, name, _) => {
                zip.start_file(name, options).map_err(io::Error::other)?;
                io::copy(&mut walk.meter.reader(File::open(&path)?), &mut zip).map(|_| ())
            }
        }
    })?;
    zip.finish().map_err(io::Error::other)?.flush()
}
