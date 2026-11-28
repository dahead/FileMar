//! Finding command-line programs filemar runs (rsync): the `PATH` and, on Windows, the folders the usual builds
//! install to (cwRsync, MSYS2, Git for Windows). Shared code; the platforms give the extra folders and the
//! executable suffix.

use std::path::{Path, PathBuf};

/// `name` in the `PATH`, else in `extra` folders; `suffix` is the executable suffix (`.exe` on Windows).
pub(crate) fn find(name: &str, suffix: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    let file = format!("{name}{suffix}");
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).chain(extra.iter().cloned()).map(|dir| dir.join(&file)).find(|p| is_program(p))
}

fn is_program(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.is_file())
}
