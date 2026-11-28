//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders: recognizing paths that lead into an archive (by name, so
//! the UI thread does no I/O, corrected by the real folders with an archive ending the folder readers have seen), and
//! extracting nested archives to a cache folder so one archive level is left.

use filemar_fs::archive::{self, ArchiveFormat, split_archive_path};
use filemar_fs::control::Control;
use filemar_fs::path::LocalPath;
use filemar_i18n::t;
use std::collections::HashSet;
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
pub(crate) fn is_archive_name(name: &str) -> bool {
    ArchiveFormat::browsable(name).is_some()
}

/// An archive filemar can extract (also 7z).
pub(crate) fn is_extractable(name: &str) -> bool {
    ArchiveFormat::from_name(name).is_some()
}

fn archive_named(c: Component) -> bool {
    c.as_os_str().to_str().is_some_and(is_archive_name)
}

/// The path has a component with an archive ending (`.zip`): it may be (or lead into) an archive; never on a
/// server. No I/O.
pub(crate) fn looks_archived(path: &Path) -> bool {
    // An archive on a server is a file there (opened through a temporary copy).
    !filemar_fs::server::is_remote(path) && path.components().any(archive_named)
}

/// The system's rules for places with the folders named like archives that the folder readers found to be real
/// ([`learn`], [`note_folder`]), for telling archives from folders when a path's kind is parsed.
pub(crate) struct LearnedFolders;

impl filemar_fs::path::PlaceRules for LearnedFolders {
    fn is_real_folder(&self, path: &Path) -> bool {
        real_folders().contains(path)
    }

    fn slash_share_lists(&self) -> bool {
        filemar_platform::place_rules().slash_share_lists
    }
}

/// The place `path` names, archives told from real folders by what the folder readers learned. No I/O.
pub(crate) fn place(path: PathBuf) -> filemar_fs::path::Place {
    filemar_fs::path::Place::parse(path, &LearnedFolders)
}

/// `path` as a path on this computer the system can open: a local folder or an item in one (also an archive file
/// itself); `None` for a virtual place, a server path or a path inside an archive. No I/O.
pub(crate) fn local_path(path: &Path) -> Option<LocalPath> {
    LocalPath::of(path, &LearnedFolders)
}

/// [`local_path`], or an error saying the item is not on this computer (translated, not the system's English
/// text for "invalid input").
pub(crate) fn require_local(path: &Path) -> io::Result<LocalPath> {
    local_path(path).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, t("common.not_on_this_computer")))
}

/// The kind of place `path` names (an item's or a row's path, not kept), archives told from real folders by what the
/// folder readers learned. No I/O.
pub(crate) fn kind_of(path: &Path) -> filemar_fs::path::PlaceKind {
    filemar_fs::path::PlaceKind::of(path, &LearnedFolders)
}

/// Whether `folder` can take new items: not virtual (This PC, the trash, a tag, search or compare view), not inside an
/// archive; a server's folder can. A virtual folder's text is a relative path: files sent there would land in a
/// folder of that name in the working directory.
pub(crate) fn takes_items(folder: &Path) -> bool {
    !folder.as_os_str().is_empty() && kind_of(folder).takes_items()
}

/// Checks the components of `path` with an archive ending on disk: real folders are remembered, an archive file ends
/// the check (and is forgotten as a folder). Blocking; the folder loader calls it on its worker.
pub(crate) fn learn(path: &Path) {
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
pub(crate) fn note_folder(folder: &Path, name: &OsStr) {
    if name.to_str().is_some_and(is_archive_name) {
        real_folders().insert(folder.join(name));
    }
}

/// A path through nested archives (`outer.zip/inner.zip/docs`) with every archive but the innermost extracted to a
/// cache folder, so that only one archive level is left (`<cache>/inner.zip/docs`). Other paths are returned as
/// they are. Blocking (extracts on first use); call it from a worker.
pub(crate) fn resolve_nested(path: &Path) -> io::Result<PathBuf> {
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
