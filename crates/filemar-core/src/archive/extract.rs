//! Extracting archives. Entries that would land outside the target folder (zip slip: `../x`, absolute
//! paths) are skipped, and so is everything that would be written through a link the archive itself brings (a link
//! `out -> /somewhere` followed by a file `out/x`): such entries are skipped by their path, and the links are made
//! last, so no other spelling of a link's path (case, a trailing dot, an 8.3 short name) leads through one. Nothing
//! is written below a link that was on disk before either (an earlier archive's `out -> ~/.config`). Without
//! `overwrite`, existing files are kept; with it, the new file is complete under a temporary name before it takes
//! the old one's place, and a link there is replaced, not written through. Links of a tar come out as links, files
//! the archive marks as executable stay so (through the platform's [`Files`]).

use super::format::ArchiveFormat;
use super::meter::Meter;
use super::{ArchiveEntry, ArchiveIndex, Link, normalize};
use crate::control::Control;
use crate::file_ops::{Files, Progress, remove_entry, temp_sibling};
use crate::naming::unique_name;
use filetime::FileTime;
use std::collections::{HashMap, HashSet};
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
    /// The archive marks the file as executable.
    pub executable: bool,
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
    files: &dyn Files,
) -> io::Result<ExtractResult> {
    extract_with(archive, items, target, overwrite, control, &Progress::default(), files)
}

/// [`extract`], adding the bytes and files written to `progress` (the totals are the caller's).
pub fn extract_with(
    archive: &Path,
    items: &[String],
    target: &Path,
    overwrite: bool,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> io::Result<ExtractResult> {
    let meter = Meter { control, progress, files };
    let name = archive.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let format = ArchiveFormat::from_name(&name).unwrap_or(ArchiveFormat::Zip);
    fs::create_dir_all(target)?;
    // Lexical, not canonicalize (\\?\ and long names on Windows): the created paths go back to the caller.
    let root = std::path::absolute(target)?;
    if format == ArchiveFormat::SevenZ {
        return super::tar::extract_7z(archive, &root, overwrite, meter);
    }
    let index = ArchiveIndex::open_cached(archive, &|| control.is_cancelled())?;
    let mut result = ExtractResult::default();
    let selected: Vec<(&ArchiveEntry, usize)> = if items.is_empty() {
        index.entries.iter().map(|e| (e, 0)).collect()
    } else {
        items
            .iter()
            .flat_map(|item| {
                // `base` from the archive's spelling: a path typed in another case can differ in length (`ẞ`, `ß`).
                let item = normalize(item);
                let base = index.spelled(&item, false).map_or(0, |s| s.rfind('/').map_or(0, |p| p + 1));
                index.subtree(&item).into_iter().map(move |e| (e, base))
            })
            .collect()
    };
    // Where the links of this archive go: nothing else of it is written at or below one of them.
    let link_paths: HashSet<PathBuf> = selected
        .iter()
        .filter(|(entry, _)| matches!(entry.link, Some(Link::Symbolic(_))))
        .filter_map(|(entry, base)| safe_join(&root, &entry.path[*base..]))
        .collect();
    let through_link =
        |path: &Path| !link_paths.is_empty() && path.ancestors().any(|p| p != root && link_paths.contains(p));
    let mut on_disk = DiskLinks::new(&root);
    let mut tops: HashSet<PathBuf> = HashSet::new();
    let mut jobs = Vec::new();
    let mut hard_links = Vec::new();
    let mut symlinks = Vec::new();
    for (entry, base) in selected {
        let relative = &entry.path[base..];
        let dest = safe_join(&root, relative).filter(|dest| match entry.link {
            Some(Link::Symbolic(_)) => !dest.parent().is_some_and(through_link),
            _ => !through_link(dest) && !on_disk.below(dest),
        });
        let Some(dest) = dest else {
            result.skipped.push(entry.path.clone());
            continue;
        };
        let top = root.join(relative.split('/').next().unwrap_or(relative));
        if !tops.contains(&top) && top.symlink_metadata().is_err() {
            result.created.push(top.clone());
        }
        tops.insert(top);
        match &entry.link {
            Some(Link::Symbolic(target)) => symlinks.push((PathBuf::from(target), dest, entry.path.clone())),
            // The file it names is written first.
            // (Only one that is extracted too: it lies below the same folder of the archive.)
            Some(Link::Hard(target)) => {
                let source = target.strip_prefix(&entry.path[..base]).and_then(|inner| safe_join(&root, inner));
                let inside = |source: &PathBuf| *source != root && !through_link(source) && !on_disk.below(source);
                match source.filter(inside) {
                    Some(source) => hard_links.push((source, dest, entry.path.clone())),
                    None => result.skipped.push(entry.path.clone()),
                }
            }
            None if entry.is_dir => {
                if let Err(e) = fs::create_dir_all(&dest) {
                    result.errors.push((entry.path.clone(), e.to_string()));
                }
            }
            None => {
                if let Some(index) = entry.index {
                    let (path, modified, executable) = (entry.path.clone(), entry.modified, entry.executable);
                    jobs.push(Job { index, dest, path, modified, executable });
                }
            }
        }
    }
    if format == ArchiveFormat::Zip {
        extract_zip(archive, jobs, overwrite, meter, &mut result)?;
    } else {
        super::tar::extract_jobs(format, archive, jobs, overwrite, meter, &mut result)?;
    }
    for (source, dest, path) in hard_links {
        if result.cancelled {
            break;
        }
        // Where the file system has no second names, a copy has the same content.
        let made = place(&dest, overwrite, files, |path| {
            fs::hard_link(&source, path).or_else(|e| match e.kind() {
                // Taken meanwhile: a copy would overwrite it.
                io::ErrorKind::AlreadyExists => Err(e),
                _ => fs::copy(&source, path).map(drop).inspect_err(|_| {
                    let _ = fs::remove_file(path);
                }),
            })
        });
        result.record_one(path, made);
    }
    // The links last: every file is written by now, so none goes through a link of this archive, whichever
    // spelling of the link's path it has. A link is not made below a link (one of this archive or one that was
    // there before): it would be made where that link leads.
    for (target, dest, path) in symlinks {
        if result.cancelled {
            break;
        }
        let made = match below_link(&root, &dest) {
            true => Ok(false),
            false => {
                place(&dest, overwrite, files, |path| files.make_link(&target, path)).map_err(|e| match e.kind() {
                    io::ErrorKind::Unsupported => {
                        io::Error::new(e.kind(), crate::i18n::t("archive.links_cannot_created_here"))
                    }
                    _ => e,
                })
            }
        };
        result.record_one(path, made);
    }
    Ok(result)
}

/// True if a folder between `root` (excluded) and `dest` is a link on disk.
fn below_link(root: &Path, dest: &Path) -> bool {
    let Some(parent) = dest.parent() else { return false };
    let is_link = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink());
    parent.ancestors().take_while(|p| *p != root).any(is_link)
}

/// Which folders below the target are links on disk, each folder looked at once (one `lstat`, not one per file).
/// Only for items written before the archive's own links are made: a folder found to be no link stays one.
pub(super) struct DiskLinks<'a> {
    root: &'a Path,
    known: HashMap<PathBuf, bool>,
}

impl<'a> DiskLinks<'a> {
    pub(super) fn new(root: &'a Path) -> Self {
        Self { root, known: HashMap::new() }
    }

    /// True if a folder between the root (excluded) and `dest` is a link on disk: writing `dest` would go through it.
    pub(super) fn below(&mut self, dest: &Path) -> bool {
        dest.parent().is_some_and(|dir| self.is_or_below_link(dir))
    }

    fn is_or_below_link(&mut self, dir: &Path) -> bool {
        if dir == self.root || !dir.starts_with(self.root) {
            return false;
        }
        if let Some(&known) = self.known.get(dir) {
            return known;
        }
        let link = dir.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink())
            || dir.parent().is_some_and(|parent| self.is_or_below_link(parent));
        self.known.insert(dir.to_path_buf(), link);
        link
    }
}

/// Puts a new item at `dest` through `make` (which creates the path it is given, and leaves nothing behind when it
/// fails). A free name is made directly; an existing file or link is replaced only with `overwrite`, by an item made
/// under a temporary name next to it that then takes its place: until then the old item stays, and a link there is
/// replaced, never written through. False: something is there and stays (a folder always does).
fn place(
    dest: &Path,
    overwrite: bool,
    files: &dyn Files,
    make: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<bool> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let old = match dest.symlink_metadata() {
        Err(_) => {
            return match make(dest) {
                Ok(()) => Ok(true),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
                Err(e) => Err(e),
            };
        }
        Ok(meta) if overwrite && !meta.is_dir() => meta,
        Ok(_) => return Ok(false),
    };
    let temp = temp_sibling(dest);
    if let Err(e) = make(&temp) {
        let _ = remove_entry(&temp);
        return Err(e);
    }
    files.unlock(dest, &old);
    fs::rename(&temp, dest).map(|()| true).inspect_err(|_| {
        let _ = remove_entry(&temp);
    })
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
            .and_then(|mut entry| write_from(&mut entry, &job, overwrite, meter));
        if !result.record(job.path, written, meter) {
            break;
        }
    }
    Ok(())
}

impl ExtractResult {
    /// Records how making the link at `path` went.
    fn record_one(&mut self, path: String, made: io::Result<bool>) {
        match made {
            Ok(true) => self.files += 1,
            Ok(false) => self.skipped.push(path),
            Err(e) => self.errors.push((path, e.to_string())),
        }
    }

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

/// Extracts the whole archive into a new folder next to it, named after it (`a`, `a (2)`, ...). An archive that
/// cannot be read leaves no folder behind.
pub fn extract_here(
    archive: &Path,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> io::Result<(PathBuf, ExtractResult)> {
    let parent = archive.parent().ok_or_else(|| io::Error::other(crate::i18n::t("common.no_parent_folder")))?;
    let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = match ArchiveFormat::stem(&name) {
        "" => "Archive",
        stem => stem,
    };
    let folder = unique_name(parent, stem, true, "");
    let mut result = match extract_with(archive, &[], &folder, false, control, progress, files) {
        Ok(result) => result,
        Err(e) => {
            // Only the folder made for it, and only while nothing is in it.
            let _ = fs::remove_dir(&folder);
            return Err(e);
        }
    };
    result.created = vec![folder.clone()];
    Ok((folder, result))
}

/// Paths are written the Windows way here (a value of `std`, so this crate needs no platform switch).
const WINDOWS_PATHS: bool = std::path::MAIN_SEPARATOR == '\\';

/// `root/relative` if it stays inside `root`, else `None`.
pub(super) fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            // Windows: a drive (`C:`) or a named stream (`file:stream`). Elsewhere `:` is a character like others.
            p if Path::new(p).is_absolute() || p.contains('\\') => return None,
            // Windows drops a trailing dot or space: `d.` would be the folder `d`.
            p if WINDOWS_PATHS && (p.contains(':') || p.ends_with(['.', ' '])) => return None,
            p => out.push(p),
        }
    }
    out.starts_with(root).then_some(out)
}

/// Writes `data` to the file of `job` (dated unless its time is 0, executable if the archive says so);
/// `Ok(false)` if something is there and `overwrite` is off (or it is a folder). A partly written file is removed,
/// and a file it replaces stays until the new one is complete (see [`place`]).
pub(super) fn write_from(data: &mut dyn Read, job: &Job, overwrite: bool, meter: Meter) -> io::Result<bool> {
    place(&job.dest, overwrite, meter.files, |path| {
        let mut out = OpenOptions::new().write(true).create_new(true).open(path)?;
        if let Err(e) = io::copy(&mut meter.reader(data), &mut out) {
            drop(out);
            let _ = fs::remove_file(path);
            return Err(e);
        }
        drop(out);
        if job.executable {
            meter.files.set_executable(path);
        }
        if job.modified != 0 {
            let _ = filetime::set_file_mtime(path, FileTime::from_unix_time(job.modified, 0));
        }
        Ok(())
    })
}
