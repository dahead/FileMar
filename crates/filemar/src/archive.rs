//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders: recognizing paths that lead into an archive (lexically,
//! so the UI thread does no I/O; the loader checks for real on its worker), and extracting items to a temporary folder
//! when they leave the archive (open, copy).

use filemar_core::archive::{self, ArchiveFormat, split_archive_path};
use filemar_core::control::Control;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// An archive that opens as a folder (ZIP, tar, tar.gz/xz/zst).
pub fn is_archive_name(name: &str) -> bool {
    ArchiveFormat::browsable(name).is_some()
}

/// An archive filemar can extract (also 7z).
pub fn is_extractable(name: &str) -> bool {
    ArchiveFormat::from_name(name).is_some()
}

/// The path has a `.zip` component: it is (or leads into) an archive.
pub fn in_archive(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str().to_str().is_some_and(is_archive_name))
}

/// Extracts `paths` that lie inside archives into a new temporary folder and returns the real paths (others are
/// returned unchanged). Blocking; call it from a worker.
pub fn materialize(paths: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut by_archive: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let path = &resolve_nested(path)?;
        match split_archive_path(path) {
            Some((archive, inner)) if !inner.is_empty() => by_archive.entry(archive).or_default().push(inner),
            _ => out.push(path.clone()),
        }
    }
    if by_archive.is_empty() {
        return Ok(out);
    }
    // In filemar's own temporary folder: closed to other users, removed when filemar exits.
    let temp = filemar_platform::temp::subfolder("zip")?;
    let control = Control::new();
    for (archive, items) in by_archive {
        let files = filemar_platform::current().files();
        let result = archive::extract(&archive, &items, &temp, false, &control, files.as_ref())?;
        if let Some((name, e)) = result.errors.first() {
            return Err(io::Error::other(format!("{name}: {e}")));
        }
        out.extend(result.created);
    }
    Ok(out)
}

/// A path through nested archives (`outer.zip/inner.zip/docs`) with every archive but the innermost extracted to a
/// cache folder, so that only one archive level is left (`<cache>/inner.zip/docs`). Other paths are returned as
/// they are. Blocking (extracts on first use); call it from a worker.
pub fn resolve_nested(path: &Path) -> io::Result<PathBuf> {
    let mut current = path.to_path_buf();
    // Each round removes one archive level; the bound only guards against surprises.
    for _ in 0..32 {
        let Some((archive, inner)) = split_archive_path(&current) else { return Ok(current) };
        let parts: Vec<&str> = inner.split('/').filter(|p| !p.is_empty()).collect();
        let Some(k) = parts.iter().position(|p| is_archive_name(p)) else { return Ok(current) };
        let cache = nested_cache(&archive, &parts[..=k].join("/"))?;
        let file = cache.join(parts[k]);
        if !file.is_file() {
            let control = Control::new();
            let files = filemar_platform::current().files();
            let result = archive::extract(&archive, &[parts[..=k].join("/")], &cache, true, &control, files.as_ref())?;
            if let Some((name, e)) = result.errors.first() {
                return Err(io::Error::other(format!("{name}: {e}")));
            }
        }
        current = file;
        current.extend(&parts[k + 1..]);
    }
    Err(io::Error::other("archives nested too deeply"))
}

/// Cache folder of an archive inside `archive`: keyed by the outer archive's path, size and time, so a changed
/// archive gets a fresh copy. It lies in filemar's own temporary folder (closed to other users, removed at exit).
fn nested_cache(archive: &Path, inner: &str) -> io::Result<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    archive.hash(&mut h);
    inner.hash(&mut h);
    if let Ok(meta) = std::fs::metadata(archive) {
        meta.len().hash(&mut h);
        meta.modified().ok().hash(&mut h);
    }
    Ok(filemar_platform::temp::dir()?.join("nested").join(format!("{:016x}", h.finish())))
}
