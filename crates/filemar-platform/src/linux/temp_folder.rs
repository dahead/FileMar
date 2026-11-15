//! The platform part of [`crate::temp`]: folders for this user alone in the shared `/tmp`.

use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;

/// Creates `dir` so that only this user can enter it; fails when it exists.
pub fn create_private(dir: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(dir)
}

pub fn process_runs(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

/// A real folder (not a link) that belongs to this user: safe to remove with its contents.
pub fn is_own_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.uid() == rustix::process::getuid().as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_folder_is_closed_to_other_users() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("private");
        create_private(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(create_private(&dir).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(is_own_folder(&dir));
        let link = base.path().join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(!is_own_folder(&link));
        assert!(process_runs(std::process::id()));
    }
}
