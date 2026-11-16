//! Compressing files and folders into a new archive: ZIP, tar, tar.gz, tar.xz or tar.zst, recursive, empty folders
//! kept. Symbolic links go in as links (never followed: their targets may be outside the selection; a ZIP marks
//! them the way Info-ZIP does, with the target text as content). What cannot be read or stored – a file without
//! read permission, a pipe – is left out and reported ([`Skipped`]); the archive is written all the same. A file
//! that fails in the middle of reading is left out of a ZIP; in a tar, whose header announced its size already,
//! the rest is filled with zeros – both are reported. Levels 0 (store) to 9; tar.zst knows
//! only "store" (0) and "fastest" (every other level), because `ruzstd` implements no other encoder level.

use super::format::ArchiveFormat;
use super::meter::{Meter, cancelled};
use super::source::Source;
use super::unix_to_dos;
use crate::control::Control;
use crate::dir_reader::unix_secs;
use crate::file_ops::scan::totals;
use crate::file_ops::{Files, JobResult, OpOutcome, Phase, Progress};
use crate::naming::split_name;
use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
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

/// Items that are not in the archive, each with the reason.
pub type Skipped = Vec<(PathBuf, String)>;

/// Writes `sources` into the new archive `target` (`level` 0–9, `None`: [`DEFAULT_LEVEL`]), reporting bytes read to
/// `progress`. Returns what had to be left out. A partial archive is deleted on error or cancellation. 7z cannot
/// be written.
pub fn compress(
    sources: &[PathBuf],
    target: &Path,
    format: ArchiveFormat,
    level: Option<u32>,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> io::Result<Skipped> {
    if format == ArchiveFormat::SevenZ {
        return Err(io::Error::new(io::ErrorKind::Unsupported, crate::i18n::t("archive.7z_archives_cannot_created")));
    }
    let (bytes, items) = sources.iter().map(|s| totals(s, control)).fold((0, 0), |a, t| (a.0 + t.bytes, a.1 + t.items));
    progress.set_totals(bytes, items);
    progress.set_phase(Phase::Running);
    let file = File::options().write(true).create_new(true).open(target)?;
    let level = level.unwrap_or(DEFAULT_LEVEL).min(9);
    let meter = Meter { control, progress, files };
    let walk = Walk { sources, target, meter, skipped: Mutex::default() };
    let result = match format {
        ArchiveFormat::Zip => write_zip(&walk, file, level),
        _ => super::write_tar::write(format, &walk, file, level, bytes + items * TAR_ITEM_OVERHEAD),
    };
    if let Err(e) = result {
        let _ = fs::remove_file(target);
        return Err(e);
    }
    Ok(walk.skipped.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// [`compress`] as the work of a job: the archive is undone by moving it to the trash.
pub fn compress_job(
    sources: &[PathBuf],
    target: &Path,
    format: ArchiveFormat,
    level: Option<u32>,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> JobResult {
    let mut outcome = OpOutcome::default();
    match compress(sources, target, format, level, control, progress, files) {
        Ok(skipped) => {
            outcome.created.push(target.to_path_buf());
            for (path, reason) in skipped {
                outcome.error(&path, reason);
            }
        }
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
    /// What was left out so far (the tar.zst writer walks on a thread of its own).
    skipped: Mutex<Skipped>,
}

/// One item to write: its path on disk, its name in the archive and its metadata.
pub(super) enum Item {
    Dir(String, fs::Metadata),
    /// An opened file and its path: an item that cannot be read never starts an entry.
    File(File, PathBuf, String, fs::Metadata),
    /// A symbolic link and its target text.
    Link(PathBuf, String, fs::Metadata),
}

impl Walk<'_> {
    /// Leaves `path` out of the archive and remembers why.
    pub fn skip(&self, path: &Path, reason: impl ToString) {
        let mut skipped = self.skipped.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        skipped.push((path.to_path_buf(), reason.to_string()));
    }

    /// Visits every folder, file and link below the sources, depth first in name order. An error of `visit` ends
    /// the walk (the archive cannot be written); an item that cannot be read is skipped.
    pub fn each(&self, mut visit: impl FnMut(Item) -> io::Result<()>) -> io::Result<()> {
        // (path on disk, name in the archive)
        let mut stack: Vec<(PathBuf, String)> = self.sources.iter().map(|p| (p.clone(), source_name(p))).collect();
        stack.reverse();
        while let Some((path, name)) = stack.pop() {
            self.meter.control.checkpoint().map_err(|_| cancelled())?;
            if path == self.target {
                continue;
            }
            self.meter.progress.set_current(&path);
            self.meter.progress.add_items(1);
            let meta = match fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(e) => {
                    self.skip(&path, e);
                    continue;
                }
            };
            if meta.is_dir() {
                // A folder that cannot be read is stored empty.
                let mut children: Vec<_> = match fs::read_dir(&path) {
                    Ok(entries) => entries.filter_map(Result::ok).map(|e| e.file_name()).collect(),
                    Err(e) => {
                        self.skip(&path, e);
                        Vec::new()
                    }
                };
                children.sort();
                for child in children.into_iter().rev() {
                    let child_name = format!("{name}/{}", child.to_string_lossy());
                    stack.push((path.join(child), child_name));
                }
                visit(Item::Dir(name, meta))?;
            } else if meta.is_file() {
                match File::open(&path) {
                    Ok(file) => visit(Item::File(file, path, name, meta))?,
                    Err(e) => self.skip(&path, e),
                }
            } else if meta.file_type().is_symlink() {
                visit(Item::Link(path, name, meta))?;
            } else {
                // A pipe, a socket, a device: reading one would never end.
                self.skip(&path, crate::i18n::t("archive.not_file_folder_not"));
            }
        }
        Ok(())
    }
}

/// The name of a source in the archive: its file name, for a drive or share root the drive letter or share name.
/// (A root has no file name; its entries got absolute paths, `/Windows/...`.)
pub(super) fn source_name(path: &Path) -> String {
    use std::path::{Component, Prefix};
    if let Some(name) = path.file_name() {
        return name.to_string_lossy().into_owned();
    }
    let prefix = path.components().find_map(|c| match c {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => Some(char::from(d).to_string()),
            Prefix::UNC(_, share) | Prefix::VerbatimUNC(_, share) => Some(share.to_string_lossy().into_owned()),
            _ => None,
        },
        _ => None,
    });
    prefix.unwrap_or_else(|| "root".to_owned())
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
        let (Item::Dir(_, meta) | Item::File(_, _, _, meta) | Item::Link(_, _, meta)) = &item;
        let options = base.last_modified_time(unix_to_dos(meta.modified().map_or(0, unix_secs)));
        match item {
            Item::Dir(name, _) => zip.add_directory(format!("{name}/"), options).map_err(io::Error::other),
            Item::File(file, path, name, meta) => {
                zip.start_file(name, options).map_err(io::Error::other)?;
                let failed = Cell::new(None);
                let copied = io::copy(&mut walk.meter.reader(Source::new(file, meta.len(), false, &failed)), &mut zip);
                match (copied, failed.take()) {
                    (Ok(_), _) => Ok(()),
                    // The file itself failed: its entry goes, the archive goes on.
                    (Err(_), Some(e)) => {
                        zip.abort_file().map_err(io::Error::other)?;
                        walk.skip(&path, e);
                        Ok(())
                    }
                    (Err(e), None) => Err(e),
                }
            }
            Item::Link(path, name, _) => match fs::read_link(&path) {
                Ok(target) => zip.add_symlink(name, target.to_string_lossy(), options).map_err(io::Error::other),
                Err(e) => {
                    walk.skip(&path, e);
                    Ok(())
                }
            },
        }
    })?;
    zip.finish().map_err(io::Error::other)?.flush()
}
