//! Extracting archives. Entries that would land outside the target folder (zip slip: `../x`, absolute
//! paths) are skipped. Without `overwrite`, existing files are kept.

use super::{ArchiveIndex, normalize};
use crate::control::Control;
use crate::naming::unique_name;
use filetime::FileTime;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader};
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

/// Extracts `items` (paths inside the archive, files or folders; empty = everything) into `target`.
/// An item `docs/a.txt` lands as `target/a.txt`: items keep their path relative to their parent.
pub fn extract(
    archive: &Path,
    items: &[String],
    target: &Path,
    overwrite: bool,
    control: &Control,
) -> io::Result<ExtractResult> {
    let index = ArchiveIndex::open(archive)?;
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(io::Error::other)?;
    fs::create_dir_all(target)?;
    let root = fs::canonicalize(target)?;
    let mut result = ExtractResult::default();
    let selected: Vec<(String, usize)> = if items.is_empty() {
        index.entries.iter().map(|e| (e.path.clone(), 0)).collect()
    } else {
        items
            .iter()
            .flat_map(|item| {
                let item = normalize(item);
                let base = item.rfind('/').map_or(0, |p| p + 1);
                index.subtree(&item).into_iter().map(move |e| (e.path.clone(), base))
            })
            .collect()
    };
    for (path, base) in selected {
        if control.checkpoint().is_err() {
            result.cancelled = true;
            break;
        }
        let relative = &path[base..];
        let Some(dest) = safe_join(&root, relative) else {
            result.skipped.push(path);
            continue;
        };
        let top = root.join(relative.split('/').next().unwrap_or(relative));
        if !result.created.contains(&top) && top.symlink_metadata().is_err() {
            result.created.push(top);
        }
        let entry = index.entries.iter().find(|e| e.path == path).expect("selected from the index");
        if entry.is_dir {
            if let Err(e) = fs::create_dir_all(&dest) {
                result.errors.push((path, e.to_string()));
            }
            continue;
        }
        let Some(i) = entry.index else { continue };
        match write_file(&mut zip, i, &dest, overwrite, entry.modified) {
            Ok(true) => result.files += 1,
            Ok(false) => result.skipped.push(path),
            Err(e) => result.errors.push((path, e.to_string())),
        }
    }
    Ok(result)
}

/// Extracts the whole archive into a new folder next to it, named after it (`a`, `a (2)`, ...).
pub fn extract_here(archive: &Path, control: &Control) -> io::Result<(PathBuf, ExtractResult)> {
    let parent = archive.parent().ok_or_else(|| io::Error::other("archive has no parent folder"))?;
    let stem = archive.file_stem().map_or_else(|| "Archive".into(), |s| s.to_string_lossy().into_owned());
    let folder = unique_name(parent, &stem, true, "");
    let mut result = extract(archive, &[], &folder, false, control)?;
    result.created = vec![folder.clone()];
    Ok((folder, result))
}

/// `root/relative` if it stays inside `root`, else `None`.
fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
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

/// Returns `Ok(false)` if the file exists and `overwrite` is off.
fn write_file(
    zip: &mut zip::ZipArchive<BufReader<File>>,
    index: usize,
    dest: &Path,
    overwrite: bool,
    modified: i64,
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
    let mut entry = zip.by_index(index).map_err(io::Error::other)?;
    if let Err(e) = io::copy(&mut entry, &mut out) {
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
