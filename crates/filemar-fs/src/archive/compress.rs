//! Compressing files and folders into a new archive: ZIP, tar, tar.gz, tar.xz or tar.zst, recursive, empty folders
//! kept. Symbolic links go in as links (never followed: their targets may be outside the selection; a ZIP marks
//! them the way Info-ZIP does, with the target text as content). What cannot be read or stored – a file without
//! read permission, a pipe – is left out and reported ([`Skipped`]); the archive is written all the same. A file
//! that fails in the middle of reading is left out of a ZIP; in a tar, whose header announced its size already,
//! the rest is filled with zeros – both are reported. Levels 0 (store) to 9; tar.zst knows
//! only "store" (0) and "fastest" (every other level), because `ruzstd` implements no other encoder level.

use super::meter::Meter;
use super::source::{Shortfall, Source};
use super::walk::{Item, Skipped, Walk};
use crate::control::Control;
use crate::path::NameShape;
use crate::path::{ArchiveFormat, LocalPath};
use crate::time::Timestamp;
use crate::transfer::totals;
use crate::transfer::{OpError, OpOutcome, Phase, Progress};
use crate::vfs::Files;
use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// The level used when none is given.
pub(crate) const DEFAULT_LEVEL: u32 = 6;

/// Name for a new archive of `format` in `dir`: `folder.zip` for one folder, `stem.zip` for one file, otherwise
/// `<current folder>.zip`; "Archive.zip" as fallback; then "name (2).zip", "name (2).tar.gz", ...
pub fn archive_name(dir: &Path, sources: &[PathBuf], format: ArchiveFormat) -> PathBuf {
    let base = match sources {
        [one] => {
            let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let shape = if one.is_dir() { NameShape::Whole } else { NameShape::File };
            shape.split(&name).stem.to_owned()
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
/// `progress`. Returns what had to be left out. A partial archive is deleted on error or cancellation. 7z cannot
/// be written.
pub(crate) fn compress(
    sources: &[PathBuf],
    target: &Path,
    format: ArchiveFormat,
    level: Option<u32>,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> io::Result<Skipped> {
    if format == ArchiveFormat::SevenZ {
        return Err(io::Error::new(io::ErrorKind::Unsupported, filemar_i18n::t("archive.7z_archives_cannot_created")));
    }
    let (bytes, items) =
        // An archive is only made of items of a local folder.
        sources.iter().map(|s| totals(&LocalPath::from_system(s.clone()), control).0).fold((0, 0), |a, t| (a.0 + t.bytes, a.1 + t.items));
    progress.set_totals(bytes, items);
    progress.set_phase(Phase::Running);
    let file = File::options().write(true).create_new(true).open(target)?;
    let level = level.unwrap_or(DEFAULT_LEVEL).min(9);
    let meter = Meter { control, progress, files };
    let walk = Walk::new(sources, target, meter);
    let result = match format {
        ArchiveFormat::Zip => write_zip(&walk, file, level),
        _ => super::write_tar::write(format, &walk, file, level, bytes + items * TAR_ITEM_OVERHEAD),
    };
    if let Err(e) = result {
        let _ = fs::remove_file(target);
        return Err(e);
    }
    Ok(walk.into_skipped())
}

/// [`compress`] as the work of a job; its outcome lists the archive (undone by moving it to the trash).
pub fn compress_job(
    sources: &[PathBuf],
    target: &Path,
    format: ArchiveFormat,
    level: Option<u32>,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> OpOutcome {
    let mut outcome = OpOutcome::default();
    match compress(sources, target, format, level, control, progress, files) {
        Ok(skipped) => {
            outcome.created.push(target.to_path_buf());
            outcome.errors.extend(skipped);
        }
        Err(_) if control.is_cancelled() => outcome.cancelled = true,
        Err(e) => outcome.errors.push(OpError::at(target, e.to_string())),
    }
    outcome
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
        let options = base.last_modified_time(to_dos(meta.modified().ok().and_then(Timestamp::from_system)));
        match item {
            Item::Dir(name, _) => zip.add_directory(format!("{name}/"), options).map_err(io::Error::other),
            Item::File(file, path, name, meta) => {
                zip.start_file(name.as_str(), options).map_err(io::Error::other)?;
                let failed = Cell::new(None);
                let copied = io::copy(
                    &mut walk.meter().reader(Source::new(file, meta.len(), Shortfall::Stop, &failed)),
                    &mut zip,
                );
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
                Ok(target) => {
                    zip.add_symlink(name.as_str(), target.to_string_lossy(), options).map_err(io::Error::other)
                }
                Err(e) => {
                    walk.skip(&path, e);
                    Ok(())
                }
            },
        }
    })?;
    zip.finish().map_err(io::Error::other)?.flush()
}

/// The DOS time ZIP stores (local time, 1980–2107); the earliest one for an unknown time.
fn to_dos(time: Option<Timestamp>) -> zip::DateTime {
    use chrono::{Datelike, Timelike};
    time.and_then(Timestamp::local)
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
