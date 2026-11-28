//! Paths into archives: a virtual path split into the archive file and the folder inside it, and an archive's own
//! names in one spelling.

use crate::place::ArchiveFormat;
use std::path::{Path, PathBuf};

/// Splits a virtual path into the archive file and the folder inside it (`/`-separated, no leading or
/// trailing `/`). `None` if the path does not lead into an archive.
pub fn split_archive_path(path: &Path) -> Option<(PathBuf, String)> {
    let mut archive = PathBuf::new();
    let mut components = path.components();
    for c in components.by_ref() {
        archive.push(c);
        let is_archive = c.as_os_str().to_str().is_some_and(|s| ArchiveFormat::browsable(s).is_some());
        if is_archive && archive.is_file() {
            let inner: Vec<String> = components.map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            return Some((archive, inner.join("/")));
        }
    }
    None
}

/// `\` -> `/`, no leading `./` or `/`, no trailing `/`.
pub(super) fn normalize(name: &str) -> String {
    let name = name.replace('\\', "/");
    name.trim_start_matches("./").trim_matches('/').to_owned()
}
