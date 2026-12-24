//! How filemar is installed on Linux: from a package manager, as an AppImage or as a plain program.

use filemar_core::update::{Installation, NoSelfUpdate, PackageKind};
use std::path::{Path, PathBuf};

/// Folders owned by a package manager (or a sandbox): such installs are updated from there, never by filemar.
const MANAGED: [&str; 5] = ["/usr/", "/nix/", "/snap/", "/app/", "/gnu/"];

pub(super) fn installation() -> Result<Installation, NoSelfUpdate> {
    let exe = std::env::current_exe().map_err(|_| NoSelfUpdate::UnknownPlace)?;
    if let Some(image) = own_appimage(&exe) {
        return Ok(Installation::new(image, PackageKind::AppImage));
    }
    let managed = MANAGED.iter().any(|prefix| exe.starts_with(Path::new(prefix)));
    if managed { Err(NoSelfUpdate::PackageManager) } else { Ok(Installation::new(exe, PackageKind::Tarball)) }
}

/// The AppImage file this process runs from, the file an update replaces. The AppImage runtime mounts (or extracts)
/// the image at `$APPDIR` and names the image file in `$APPIMAGE`; child processes inherit both variables, so they
/// count only when this program lies inside `$APPDIR`. Otherwise a filemar started from the terminal of another
/// AppImage application would take that application's file for its own and replace it on update.
fn own_appimage(exe: &Path) -> Option<PathBuf> {
    let dir = std::env::var_os("APPDIR").map(PathBuf::from).filter(|dir| dir.is_absolute())?;
    // `current_exe` is the resolved path (`/proc/self/exe`), so the folder is compared resolved as well.
    if !exe.starts_with(dir.canonicalize().ok()?) {
        return None;
    }
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|image| image.is_absolute() && image.is_file())
}
