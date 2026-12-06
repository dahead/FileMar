//! Extracting archives. Entries that would land outside the target folder (zip slip: `../x`, absolute
//! paths) are skipped, and so is everything that would be written through a link the archive itself brings (a link
//! `out -> /somewhere` followed by a file `out/x`): such entries are skipped by their path, and the links are made
//! last, so no other spelling of a link's path (case, a trailing dot, an 8.3 short name) leads through one. Nothing
//! is written below a link that was on disk before either (an earlier archive's `out -> ~/.config`). With
//! [`Existing::Keep`] existing files are kept; with [`Existing::Replace`] the new file is complete under a temporary
//! name before it takes the old one's place, and a link there is replaced, not written through. Links of a tar come
//! out as links, files the archive marks as executable stay so (through the platform's [`Files`]).

use super::cache::open_cached;
use super::entry::{ArchiveEntry, EntryKind, Link};
use super::index::Among;
use super::meter::Meter;
use super::write::{
    DiskLinks, Existing, ExtractError, ExtractResult, Job, Output, place, record, record_one, safe_join, write_from,
};
use crate::control::Control;
use crate::path::{ArchiveFile, ArchiveFormat, ArchivePath, FolderFormat};
use crate::path::{NameShape, unique_name};
use crate::transfer::Progress;
use crate::vfs::Files;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

/// Extracts `items` (files or folders inside the archive; empty = everything) into `target`.
/// An item `docs/a.txt` lands as `target/a.txt`: items keep their path relative to their parent. A 7z archive is
/// always extracted whole.
pub fn extract(
    archive: &ArchiveFile,
    items: &[ArchivePath],
    target: &Path,
    existing: Existing,
    control: &Control,
    files: &dyn Files,
) -> io::Result<ExtractResult> {
    extract_with(archive, items, target, existing, control, &Progress::default(), files)
}

/// [`extract`], adding the bytes and files written to `progress` (the totals are the caller's).
pub fn extract_with(
    archive: &ArchiveFile,
    items: &[ArchivePath],
    target: &Path,
    existing: Existing,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> io::Result<ExtractResult> {
    let meter = Meter { control, progress, files };
    fs::create_dir_all(target)?;
    // Lexical, not canonicalize (\\?\ and long names on Windows): the created paths go back to the caller.
    let root = std::path::absolute(target)?;
    let path = archive.path.as_path();
    let format = match archive.format {
        ArchiveFormat::Folder(format) => format,
        ArchiveFormat::SevenZ => return super::tar::extract_7z(path, &root, existing, meter),
    };
    let index = open_cached(path, format, control)?;
    let mut result = ExtractResult::default();
    // Each entry with the folder its path is written relative to: the parent of the item it was selected by.
    let selected: Vec<(&ArchiveEntry, ArchivePath)> = if items.is_empty() {
        index.entries.iter().map(|e| (e, ArchivePath::root())).collect()
    } else {
        items
            .iter()
            .flat_map(|item| {
                // The parent in the archive's spelling: a path typed in another case can differ in length (`ẞ`, `ß`).
                let base = index.spelled(item, Among::Entries).and_then(ArchivePath::parent).unwrap_or_default();
                index.subtree(item).into_iter().map(move |e| (e, base.clone()))
            })
            .collect()
    };
    // Where the links of this archive go: nothing else of it is written at or below one of them.
    let link_paths: HashSet<PathBuf> = selected
        .iter()
        .filter(|(entry, _)| matches!(entry.kind, EntryKind::Link(Link::Symbolic(_))))
        .filter_map(|(entry, base)| safe_join(&root, entry.path.below(base)?))
        .collect();
    let through_link =
        |path: &Path| !link_paths.is_empty() && path.ancestors().any(|p| p != root && link_paths.contains(p));
    let mut on_disk = DiskLinks::new(&root);
    let mut tops: HashSet<PathBuf> = HashSet::new();
    let mut jobs = Vec::new();
    let mut hard_links = Vec::new();
    let mut symlinks = Vec::new();
    for (entry, base) in selected {
        let Some(relative) = entry.path.below(&base) else { continue };
        let dest = safe_join(&root, relative).filter(|dest| match entry.kind {
            EntryKind::Link(Link::Symbolic(_)) => !dest.parent().is_some_and(through_link),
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
        match &entry.kind {
            EntryKind::Link(Link::Symbolic(target)) => symlinks.push((PathBuf::from(target), dest, entry.path.clone())),
            // The file it names is written first.
            // (Only one that is extracted too: it lies below the same folder of the archive.)
            EntryKind::Link(Link::Hard(target)) => {
                let source = target.below(&base).and_then(|inner| safe_join(&root, inner));
                let inside = |source: &PathBuf| *source != root && !through_link(source) && !on_disk.below(source);
                match source.filter(inside) {
                    Some(source) => hard_links.push((source, dest, entry.path.clone())),
                    None => result.skipped.push(entry.path.clone()),
                }
            }
            EntryKind::Folder => {
                if let Err(e) = fs::create_dir_all(&dest) {
                    result.errors.push(ExtractError { path: entry.path.clone(), error: e.into() });
                }
            }
            &EntryKind::File { index, executable, .. } => {
                let out = Output { dest, path: entry.path.clone(), modified: entry.modified, executable };
                jobs.push(Job { index, out });
            }
        }
    }
    match format {
        FolderFormat::Zip => extract_zip(path, jobs, existing, meter, &mut result)?,
        FolderFormat::Tar(compression) => {
            super::tar::extract_jobs(compression, path, jobs, existing, meter, &mut result)?;
        }
    }
    for (source, dest, path) in hard_links {
        if result.cancelled {
            break;
        }
        // Where the file system has no second names, a copy has the same content.
        let made = place(&dest, existing, files, |path| {
            fs::hard_link(&source, path).or_else(|e| match e.kind() {
                // Taken meanwhile: a copy would overwrite it.
                io::ErrorKind::AlreadyExists => Err(e),
                _ => fs::copy(&source, path).map(drop).inspect_err(|_| {
                    let _ = fs::remove_file(path);
                }),
            })
        });
        record_one(&mut result, path, made);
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
            false => place(&dest, existing, files, |path| files.make_link(&target, path)).map_err(|e| match e.kind() {
                io::ErrorKind::Unsupported => {
                    io::Error::new(e.kind(), filemar_i18n::t("archive.links_cannot_created_here"))
                }
                _ => e,
            }),
        };
        record_one(&mut result, path, made);
    }
    Ok(result)
}

/// True if a folder between `root` (excluded) and `dest` is a link on disk.
fn below_link(root: &Path, dest: &Path) -> bool {
    let Some(parent) = dest.parent() else { return false };
    let is_link = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink());
    parent.ancestors().take_while(|p| *p != root).any(is_link)
}

fn extract_zip(
    archive: &Path,
    jobs: Vec<Job>,
    existing: Existing,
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
            .by_index(job.index.0)
            .map_err(io::Error::other)
            .and_then(|mut entry| write_from(&mut entry, &job.out, existing, meter));
        if !record(result, job.out.path, written, meter) {
            break;
        }
    }
    Ok(())
}

/// Extracts the whole archive into a new folder next to it, named after it (`a`, `a (2)`, ...). An archive that
/// cannot be read leaves no folder behind.
pub fn extract_here(
    archive: &ArchiveFile,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> io::Result<(PathBuf, ExtractResult)> {
    let path = archive.path.as_path();
    let parent = path.parent().ok_or_else(|| io::Error::other(filemar_i18n::t("common.no_parent_folder")))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = ArchiveFormat::stem(&name).unwrap_or("Archive");
    let folder = unique_name(parent, stem, NameShape::Whole, None);
    let mut result = match extract_with(archive, &[], &folder, Existing::Keep, control, progress, files) {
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
