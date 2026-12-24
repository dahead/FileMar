//! The system's part of the temporary folder (common `temp_dir`): folders for this user alone in the shared `/tmp`.

use crate::common::temp_dir::TempRules;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;

pub(crate) struct NativeTemp;

impl TempRules for NativeTemp {
    /// Creates `dir` so that only this user can enter it; fails when it exists.
    fn create_private(&self, dir: &Path) -> io::Result<()> {
        DirBuilder::new().mode(0o700).create(dir)
    }

    fn process_runs(&self, pid: u32) -> bool {
        use rustix::process::{Pid, test_kill_process};
        let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else { return false };
        // A process of another user refuses the signal, and so it runs.
        matches!(test_kill_process(pid), Ok(()) | Err(rustix::io::Errno::PERM))
    }

    /// A real folder (not a link) that belongs to this user: safe to remove with its contents.
    fn is_own_folder(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.uid() == rustix::process::getuid().as_raw())
    }
}
