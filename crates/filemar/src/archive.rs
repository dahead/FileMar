//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders: recognizing paths that lead into an archive (by name, so
//! the UI thread does no I/O, corrected by the real folders with an archive ending the folder readers have seen), and
//! extracting items to a temporary folder when they leave the archive (open, copy).

use filemar_core::archive::{self, ArchiveFormat, split_archive_path};
use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::place::LocalPath;
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// Real folders whose name has an archive ending (`backup.zip/`), as the folder readers found them. A static, not a
/// GPUI global: the folder readers record them on their worker threads.
static REAL_FOLDERS: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

fn real_folders() -> std::sync::MutexGuard<'static, HashSet<PathBuf>> {
    REAL_FOLDERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// An archive that opens as a folder (ZIP, tar, tar.gz/xz/zst).
pub fn is_archive_name(name: &str) -> bool {
    ArchiveFormat::browsable(name).is_some()
}

/// An archive filemar can extract (also 7z).
pub fn is_extractable(name: &str) -> bool {
    ArchiveFormat::from_name(name).is_some()
}

fn archive_named(c: Component) -> bool {
    c.as_os_str().to_str().is_some_and(is_archive_name)
}

/// The path has a component with an archive ending (`.zip`): it may be (or lead into) an archive; never on a
/// server. No I/O.
pub fn looks_archived(path: &Path) -> bool {
    // An archive on a server is a file there (opened through a temporary copy).
    !filemar_core::remote::is_remote(path) && path.components().any(archive_named)
}

/// The system's rules for places with the folders named like archives that the folder readers found to be real
/// ([`learn`], [`note_folder`]), for telling archives from folders when a path's kind is parsed.
pub struct LearnedFolders;

impl filemar_core::place::PlaceRules for LearnedFolders {
    fn is_real_folder(&self, path: &Path) -> bool {
        real_folders().contains(path)
    }

    fn slash_share_lists(&self) -> bool {
        filemar_platform::place_rules().slash_share_lists
    }
}

/// The place `path` names, archives told from real folders by what the folder readers learned. No I/O.
pub fn place(path: PathBuf) -> filemar_core::place::Place {
    filemar_core::place::Place::parse(path, &LearnedFolders)
}

/// `path` as a path on this computer the system can open: a local folder or an item in one (also an archive file
/// itself); `None` for a virtual place, a server path or a path inside an archive. No I/O.
pub fn local_path(path: &Path) -> Option<LocalPath> {
    LocalPath::of(path, &LearnedFolders)
}

/// [`local_path`], or an error saying the item is not on this computer (translated, not the system's English
/// text for "invalid input").
pub fn require_local(path: &Path) -> io::Result<LocalPath> {
    local_path(path).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, t("common.not_on_this_computer")))
}

/// The kind of place `path` names (an item's or a row's path, not kept), archives told from real folders by what the
/// folder readers learned. No I/O.
pub fn kind_of(path: &Path) -> filemar_core::place::PlaceKind {
    filemar_core::place::PlaceKind::of(path, &LearnedFolders)
}

/// Checks the components of `path` with an archive ending on disk: real folders are remembered, an archive file ends
/// the check (and is forgotten as a folder). Blocking; the folder loader calls it on its worker.
pub fn learn(path: &Path) {
    let mut prefix = PathBuf::with_capacity(path.as_os_str().len());
    for c in path.components() {
        prefix.push(c);
        if !archive_named(c) {
            continue;
        }
        let is_dir = std::fs::metadata(&prefix).is_ok_and(|m| m.is_dir());
        if is_dir {
            real_folders().insert(prefix.clone());
        } else {
            real_folders().remove(&prefix);
            return;
        }
    }
}

/// A folder reader listed the folder `name` in `folder`: if it has an archive ending, it is a real folder.
pub fn note_folder(folder: &Path, name: &OsStr) {
    if name.to_str().is_some_and(is_archive_name) {
        real_folders().insert(folder.join(name));
    }
}

/// Extracts `paths` that lie inside archives into a new temporary folder and returns the real paths (others are
/// returned unchanged); files on a server are downloaded there. Blocking; call it from a worker.
pub fn materialize(paths: &[PathBuf]) -> io::Result<Vec<LocalPath>> {
    materialize_with(paths, &Control::new(), &mut |_| {})
}

/// [`materialize`], stopped by `control` (then failing with `Cancelled`); `made` hears of the temporary folder as
/// soon as it exists (whoever started it removes it when the copies are not needed after all).
pub fn materialize_with(
    paths: &[PathBuf],
    control: &Control,
    made: &mut dyn FnMut(&Path),
) -> io::Result<Vec<LocalPath>> {
    if paths.iter().any(|p| filemar_core::remote::is_remote(p)) {
        // Files on a server (one folder's selection): fresh local copies.
        return crate::remote_files::open_copies(paths);
    }
    let mut by_archive: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let path = &resolve_nested(path)?;
        match split_archive_path(path) {
            Some((archive, inner)) if !inner.is_empty() => by_archive.entry(archive).or_default().push(inner),
            _ => out.push(require_local(path)?),
        }
    }
    if by_archive.is_empty() {
        return Ok(out);
    }
    // In filemar's own temporary folder: closed to other users, removed when filemar exits.
    let temp = filemar_platform::temp::subfolder("zip")?;
    made(&temp);
    for (archive, items) in by_archive {
        let files = filemar_platform::current().files();
        let result = archive::extract(&archive, &items, &temp, false, control, files.as_ref())?;
        // Stopped, the copies are partial: no result rather than one that looks whole.
        if result.cancelled {
            return Err(filemar_core::control::Cancelled.into());
        }
        if let Some((name, e)) = result.errors.first() {
            return Err(io::Error::other(format!("{name}: {e}")));
        }
        // Extracted into filemar's own temporary folder.
        out.extend(result.created.into_iter().map(LocalPath::from_system));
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
    Err(io::Error::other(t("archive.nested_too_deeply")))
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
