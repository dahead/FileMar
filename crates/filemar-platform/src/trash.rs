//! Recycle bin (Windows) and freedesktop trash (Linux) through the `trash` crate, which hides the platform
//! differences. On Windows the crate initializes COM single-threaded (STA) per thread; the other COM users of
//! this crate use the same model.

use filemar_core::file_ops::Trash;
use filemar_core::paths::PathCase;
use std::io;
use std::path::{Path, PathBuf};

pub struct SystemTrash {
    case: PathCase,
}

impl SystemTrash {
    pub fn new(case: PathCase) -> Self {
        Self { case }
    }
}

impl Trash for SystemTrash {
    fn trash(&self, paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
        if paths.is_empty() || trash::delete_all(paths).is_ok() {
            return Vec::new();
        }
        // The batch failed somewhere: retry one by one to learn which paths failed (the others may already be
        // in the trash; those are skipped because they no longer exist).
        paths
            .iter()
            .filter(|p| p.symlink_metadata().is_ok())
            .filter_map(|p| trash::delete(p).err().map(|e| (p.clone(), message(&e))))
            .collect()
    }

    fn restore(&self, original: &Path) -> io::Result<()> {
        if original.symlink_metadata().is_ok() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "The original location is taken"));
        }
        let items = trash::os_limited::list().map_err(|e| io::Error::other(message(&e)))?;
        let keys = [self.case.path_key(original), self.case.path_key(&canonical(original))];
        let newest = items
            .into_iter()
            .filter(|item| keys.contains(&self.case.path_key(&item.original_path())))
            .max_by_key(|item| item.time_deleted)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Not found in the trash"))?;
        trash::os_limited::restore_all([newest]).map_err(|e| io::Error::other(message(&e)))
    }
}

/// `original` with its (existing) parent folder canonicalized: the trash records full long paths, while the
/// caller may use a short name (Windows 8.3 `SCHULT~1`) or a symbolic link.
fn canonical(original: &Path) -> PathBuf {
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
        trash::Error::RestoreCollision { path, .. } => format!("{} already exists", path.display()),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moves a real file to the user's trash and restores it again.
    #[test]
    fn trash_and_restore_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("filemar-trash-test-{}.txt", std::process::id());
        let file = dir.path().join(name);
        std::fs::write(&file, "trash me").unwrap();
        let trash = SystemTrash::new(crate::current().path_case());
        // Temp folders on some Linux systems have no usable trash (other file system than home): skip there.
        let failed = trash.trash(std::slice::from_ref(&file));
        if !failed.is_empty() {
            eprintln!("trash not available here: {failed:?}");
            return;
        }
        assert!(!file.exists());
        trash.restore(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "trash me");
    }

    #[test]
    fn restore_refuses_taken_target() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("taken.txt");
        std::fs::write(&file, "x").unwrap();
        let err = SystemTrash::new(PathCase::Sensitive).restore(&file).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    }
}
