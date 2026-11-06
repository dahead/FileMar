//! Compressing files and folders into a new ZIP archive (deflate, recursive, empty folders kept).

use super::unix_to_dos;
use crate::control::Control;
use crate::dir_reader::unix_secs;
use crate::naming::{split_name, unique_name};
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// Name for a new archive in `dir`: `folder.zip` for one folder, `stem.zip` for one file, otherwise
/// `<current folder>.zip`; "Archive.zip" as fallback; then "name (2).zip", ...
pub fn archive_name(dir: &Path, sources: &[PathBuf]) -> PathBuf {
    let base = match sources {
        [one] => {
            let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            split_name(&name, one.is_dir()).0.to_owned()
        }
        _ => dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    };
    let base = if base.trim().is_empty() { "Archive".to_owned() } else { base };
    unique_name(dir, &format!("{base}.zip"), false, "")
}

/// Writes `sources` into the new archive `target`. A partial archive is deleted on error or cancellation.
pub fn compress(sources: &[PathBuf], target: &Path, control: &Control) -> io::Result<()> {
    let file = File::options().write(true).create_new(true).open(target)?;
    let result = write_all(sources, file, target, control);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

fn write_all(sources: &[PathBuf], file: File, target: &Path, control: &Control) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(BufWriter::new(file));
    let base = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    // (path on disk, name in the archive)
    let mut stack: Vec<(PathBuf, String)> = sources
        .iter()
        .map(|p| (p.clone(), p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
        .collect();
    stack.reverse();
    while let Some((path, name)) = stack.pop() {
        control.checkpoint().map_err(|_| io::Error::new(io::ErrorKind::Interrupted, "cancelled"))?;
        if path == target {
            continue;
        }
        let meta = fs::symlink_metadata(&path)?;
        let options = base.last_modified_time(unix_to_dos(meta.modified().map_or(0, unix_secs)));
        if meta.is_dir() {
            zip.add_directory(format!("{name}/"), options).map_err(io::Error::other)?;
            let mut children: Vec<_> = fs::read_dir(&path)?.filter_map(Result::ok).map(|e| e.file_name()).collect();
            children.sort();
            for child in children.into_iter().rev() {
                let child_name = format!("{name}/{}", child.to_string_lossy());
                stack.push((path.join(child), child_name));
            }
        } else if meta.is_file() {
            zip.start_file(name, options).map_err(io::Error::other)?;
            io::copy(&mut File::open(&path)?, &mut zip)?;
        }
        // Symbolic links are skipped: their targets may be outside the selection.
    }
    zip.finish().map_err(io::Error::other)?;
    Ok(())
}
