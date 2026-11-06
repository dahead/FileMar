//! ZIP files as read-only folders: recognizing paths that lead into an archive (lexically, so the UI thread does no
//! I/O; the loader checks for real on its worker), and extracting items to a temporary folder when they leave the
//! archive (open, copy).

use filemar_core::control::Control;
use filemar_core::zip_archive::{self, split_zip_path};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

pub fn is_zip_name(name: &str) -> bool {
    name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".zip")
}

/// The path has a `.zip` component: it is (or leads into) an archive.
pub fn in_zip(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str().to_str().is_some_and(is_zip_name))
}

/// Extracts `paths` that lie inside archives into a new temporary folder and returns the real paths (others are
/// returned unchanged). Blocking; call it from a worker.
pub fn materialize(paths: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut by_archive: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        match split_zip_path(path) {
            Some((archive, inner)) if !inner.is_empty() => by_archive.entry(archive).or_default().push(inner),
            _ => out.push(path.clone()),
        }
    }
    if by_archive.is_empty() {
        return Ok(out);
    }
    let temp = std::env::temp_dir().join(format!("filemar-zip-{}", filemar_core::ids::new_id()));
    let control = Control::new();
    for (archive, items) in by_archive {
        let result = zip_archive::extract(&archive, &items, &temp, false, &control)?;
        if let Some((name, e)) = result.errors.first() {
            return Err(io::Error::other(format!("{name}: {e}")));
        }
        out.extend(result.created);
    }
    Ok(out)
}
