//! Finding command-line programs on macOS. A program started from the Finder gets a `PATH` with the system's folders
//! only, so those Homebrew and MacPorts install to are looked through as well.

use std::path::PathBuf;

/// Homebrew on Apple Silicon, Homebrew on Intel (and programs installed by hand), MacPorts.
const INSTALL_FOLDERS: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

pub(super) fn find(name: &str) -> Option<PathBuf> {
    crate::common::programs::find(name, "", &INSTALL_FOLDERS.map(PathBuf::from))
}
