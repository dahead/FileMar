//! Whether a path can go to the freedesktop trash: on the home folder's file system into the home trash, elsewhere
//! into the trash at the top of the mounted file system (`.Trash/$uid` under a sticky `.Trash`, or `.Trash-$uid`,
//! made when the top is writable). No size limit applies.

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The sticky bit a shared `.Trash` folder must have.
const STICKY: u32 = 0o1000;

pub(super) fn room(path: &Path) -> Option<u64> {
    // A link goes to the trash as itself, so the folder holding the entry decides.
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(path);
    let dev = std::fs::metadata(folder).ok()?.dev();
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let home_dev = std::fs::metadata(data.join("Trash")).or_else(|_| std::fs::metadata(&data)).ok()?.dev();
    if dev == home_dev {
        return Some(u64::MAX);
    }
    let top = mount_top(folder, dev);
    let uid = rustix::process::getuid().as_raw();
    let shared = top.join(".Trash");
    let shared_ok =
        std::fs::symlink_metadata(&shared).is_ok_and(|m| m.is_dir() && m.permissions().mode() & STICKY != 0);
    let own = top.join(format!(".Trash-{uid}"));
    let usable = shared_ok
        || std::fs::metadata(&own).is_ok_and(|m| m.is_dir())
        || rustix::fs::access(&top, rustix::fs::Access::WRITE_OK).is_ok();
    usable.then_some(u64::MAX)
}

/// The top folder of the file system `dev` that holds `folder`.
fn mount_top(folder: &Path, dev: u64) -> PathBuf {
    let mut top = folder.to_path_buf();
    while let Some(parent) = top.parent() {
        if std::fs::metadata(parent).map_or(true, |m| m.dev() != dev) {
            break;
        }
        top = parent.to_path_buf();
    }
    top
}
