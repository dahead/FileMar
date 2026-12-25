use crate::types::FileDetails;
use filemar_fs::listing::UnixMode;
use filemar_fs::path::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

/// Details, permissions and links of single items ([`crate::Platform::items`]).
pub trait Items: Send + Sync {
    /// Owner, permissions, version resource and signature of `path` (blocking: call from a worker).
    fn file_details(&self, path: &LocalPath) -> FileDetails;
    /// Sets the Unix permission bits of `path` (where [`FileDetails::mode`] is known).
    fn set_permissions(&self, path: &LocalPath, mode: UnixMode) -> io::Result<()>;
    /// Creates `link` pointing to `target`: what [`crate::Capabilities::shortcut`] names, a shell link (`.lnk`) or a
    /// symbolic link. Blocking: call it from a worker.
    fn create_link(&self, target: &Path, link: &LocalPath) -> io::Result<()>;
    /// Creates the symbolic link `link` to `target` ("Paste as link", link drops). Windows allows them only in
    /// Developer Mode or elevated; the error then says so. Blocking: call it from a worker.
    fn create_symlink(&self, target: &Path, link: &LocalPath) -> io::Result<()>;
    /// The target of a shortcut file (Windows `.lnk`, a Finder alias), so a shortcut to a folder opens that folder in filemar;
    /// `None` for other files (symbolic links are followed by the file system itself). Blocking: workers only.
    fn shortcut_target(&self, _link: &LocalPath) -> Option<PathBuf> {
        None
    }
    /// Whether the folder `path` is shown to the user as one file (a macOS package, such as an application).
    /// Blocking: call it from a worker.
    fn is_package(&self, _path: &LocalPath) -> bool {
        false
    }
}
