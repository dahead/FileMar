//! Explorer's shell folder names (`shell:Downloads`) on Linux: the matching XDG user folders.

use super::{locations, xdg};
use std::path::PathBuf;

/// The folder of a `shell:` name, `None` for names without a folder here (and for `::{CLSID}`).
pub(super) fn shell_folder(name: &str) -> Option<PathBuf> {
    let name = name.get(..6).filter(|s| s.eq_ignore_ascii_case("shell:")).map(|_| &name[6..])?;
    let home = xdg::home();
    let key = match name.to_ascii_lowercase().as_str() {
        "profile" | "userprofiles" | "usersfilesfolder" => return Some(home),
        "desktop" | "desktopfolder" => "DESKTOP",
        "downloads" => "DOWNLOAD",
        "personal" | "documents" | "documentslibrary" => "DOCUMENTS",
        "my pictures" | "pictures" | "pictureslibrary" => "PICTURES",
        "my music" | "music" | "musiclibrary" => "MUSIC",
        "my video" | "videos" | "videoslibrary" => "VIDEOS",
        "templates" => "TEMPLATES",
        "public" => "PUBLICSHARE",
        _ => return None,
    };
    let text = std::fs::read_to_string(xdg::config_home().join("user-dirs.dirs")).unwrap_or_default();
    locations::parse_user_dirs(&text, &home).into_iter().find(|(k, _)| k == key).map(|(_, path)| path)
}
