//! Recycle bin (Windows) and freedesktop trash (Linux) through the `trash` crate, which hides the platform
//! differences. On Windows the crate initializes COM single-threaded (STA) per thread; the other COM users of
//! this crate use the same model.

use filemar_core::file_ops::{OpError, Trash};
use filemar_core::paths::PathCase;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The deletion time of a trash item (its id) finer than the crate's seconds, when the platform records one.
pub type PreciseTime = fn(&std::ffi::OsStr) -> Option<u64>;

pub struct SystemTrash {
    case: PathCase,
    precise: Option<PreciseTime>,
}

impl SystemTrash {
    pub fn new(case: PathCase) -> Self {
        Self { case, precise: None }
    }

    /// Breaks ties of two items deleted in the same second with `precise` (Windows: the `$I` file's time).
    pub fn with_precise_time(case: PathCase, precise: PreciseTime) -> Self {
        Self { case, precise: Some(precise) }
    }

    /// Whether `item` was deleted after `than`.
    fn newer(&self, item: &trash::TrashItem, than: &trash::TrashItem) -> bool {
        if item.time_deleted != than.time_deleted {
            return item.time_deleted > than.time_deleted;
        }
        let precise = |i: &trash::TrashItem| self.precise.and_then(|f| f(&i.id));
        precise(item) > precise(than)
    }
}

impl Trash for SystemTrash {
    fn trash(&self, paths: &[PathBuf]) -> Vec<OpError> {
        if paths.is_empty() || trash::delete_all(paths).is_ok() {
            return Vec::new();
        }
        // The batch failed somewhere: retry one by one to learn which paths failed (the others may already be
        // in the trash; those are skipped because they no longer exist).
        paths
            .iter()
            .filter(|p| p.symlink_metadata().is_ok())
            .filter_map(|p| trash::delete(p).err().map(|e| OpError::new(p.clone(), message(&e))))
            .collect()
    }

    fn restore(&self, originals: &[PathBuf]) -> Vec<OpError> {
        if originals.is_empty() {
            return Vec::new();
        }
        let items = match trash::os_limited::list() {
            Ok(items) => items,
            Err(e) => {
                let text = message(&e);
                return originals.iter().map(|p| OpError::new(p.clone(), text.clone())).collect();
            }
        };
        // Each original under its own and its canonical key; items match against these (one pass over the trash).
        let mut wanted: HashMap<String, usize> = HashMap::with_capacity(originals.len() * 2);
        let mut parents = Canonical::default();
        for (i, original) in originals.iter().enumerate() {
            wanted.entry(self.case.path_key(original)).or_insert(i);
            wanted.entry(self.case.path_key(&parents.of(original))).or_insert(i);
        }
        let mut newest: Vec<Option<trash::TrashItem>> = (0..originals.len()).map(|_| None).collect();
        for item in items {
            let Some(&i) = wanted.get(&self.case.path_key(&item.original_path())) else { continue };
            if newest[i].as_ref().is_none_or(|n| self.newer(&item, n)) {
                newest[i] = Some(item);
            }
        }
        let mut errors = Vec::new();
        for (original, item) in originals.iter().zip(newest) {
            let result = match item {
                _ if original.symlink_metadata().is_ok() => {
                    Err(filemar_core::i18n::t("platform.original_location_taken").to_owned())
                }
                None => Err(filemar_core::i18n::t("platform.not_found_trash").to_owned()),
                Some(item) => trash::os_limited::restore_all([item]).map_err(|e| message(&e)),
            };
            if let Err(text) = result {
                errors.push(OpError::new(original.clone(), text));
            }
        }
        errors
    }
}

/// [`canonical`] with the last parent folder remembered: the items of one undo mostly share their folder.
#[derive(Default)]
struct Canonical {
    last: Option<(PathBuf, PathBuf)>,
}

impl Canonical {
    fn of(&mut self, original: &Path) -> PathBuf {
        let (Some(parent), Some(name)) = (original.parent(), original.file_name()) else { return original.into() };
        if let Some((from, to)) = &self.last
            && from == parent
        {
            return to.join(name);
        }
        let done = canonical(original);
        if let Some(to) = done.parent() {
            self.last = Some((parent.to_path_buf(), to.to_path_buf()));
        }
        done
    }
}

/// `original` with its (existing) parent folder canonicalized: the trash records full long paths, while the
/// caller may use a short name (Windows 8.3 `SCHULT~1`) or a symbolic link.
pub(crate) fn canonical(original: &Path) -> PathBuf {
    let (Some(parent), Some(name)) = (original.parent(), original.file_name()) else { return original.into() };
    let Ok(parent) = std::fs::canonicalize(parent) else { return original.into() };
    let text = parent.to_string_lossy();
    // Windows: canonicalize returns a verbatim path (`\\?\C:\...`, `\\?\UNC\server\share`).
    let plain = match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(unc), _) => PathBuf::from(format!(r"\\{unc}")),
        (None, Some(local)) => PathBuf::from(local),
        _ => parent.clone(),
    };
    plain.join(name)
}

fn message(e: &trash::Error) -> String {
    match e {
        trash::Error::Os { description, .. } => description.clone(),
        trash::Error::RestoreCollision { path, .. } => filemar_core::tf!("common.x_already_exists", path.display()),
        other => other.to_string(),
    }
}
