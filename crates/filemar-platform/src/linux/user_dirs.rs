//! The XDG user folders (`~/.config/user-dirs.dirs`): which folder each one is, the sidebar kind it shows as and the
//! Explorer shell folder names (`shell:Downloads`) that lead to it.

use super::xdg;
use crate::types::LocationKind;
use std::path::{Path, PathBuf};

/// One of the user folders `user-dirs.dirs` names (`XDG_<KEY>_DIR`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum XdgUserDir {
    Desktop,
    Download,
    Documents,
    Pictures,
    Music,
    Videos,
    Templates,
    PublicShare,
}

impl XdgUserDir {
    const ALL: [XdgUserDir; 8] = [
        XdgUserDir::Desktop,
        XdgUserDir::Download,
        XdgUserDir::Documents,
        XdgUserDir::Pictures,
        XdgUserDir::Music,
        XdgUserDir::Videos,
        XdgUserDir::Templates,
        XdgUserDir::PublicShare,
    ];

    /// The folders the sidebar shows, in its order.
    pub(super) const SIDEBAR: [XdgUserDir; 6] = [
        XdgUserDir::Desktop,
        XdgUserDir::Download,
        XdgUserDir::Documents,
        XdgUserDir::Pictures,
        XdgUserDir::Music,
        XdgUserDir::Videos,
    ];

    /// Its key in `user-dirs.dirs`: `XDG_<key>_DIR`.
    fn key(self) -> &'static str {
        match self {
            XdgUserDir::Desktop => "DESKTOP",
            XdgUserDir::Download => "DOWNLOAD",
            XdgUserDir::Documents => "DOCUMENTS",
            XdgUserDir::Pictures => "PICTURES",
            XdgUserDir::Music => "MUSIC",
            XdgUserDir::Videos => "VIDEOS",
            XdgUserDir::Templates => "TEMPLATES",
            XdgUserDir::PublicShare => "PUBLICSHARE",
        }
    }

    /// The kind it shows as in the sidebar.
    pub(super) fn location_kind(self) -> LocationKind {
        match self {
            XdgUserDir::Desktop => LocationKind::Desktop,
            XdgUserDir::Download => LocationKind::Downloads,
            XdgUserDir::Documents => LocationKind::Documents,
            XdgUserDir::Pictures => LocationKind::Pictures,
            XdgUserDir::Music => LocationKind::Music,
            XdgUserDir::Videos => LocationKind::Videos,
            XdgUserDir::Templates | XdgUserDir::PublicShare => LocationKind::Folder,
        }
    }

    /// The user folder an Explorer shell folder name (`shell:` left out, in any case) leads to.
    pub(super) fn of_shell_name(name: &str) -> Option<XdgUserDir> {
        Some(match name.to_ascii_lowercase().as_str() {
            "desktop" | "desktopfolder" => XdgUserDir::Desktop,
            "downloads" => XdgUserDir::Download,
            "personal" | "documents" | "documentslibrary" => XdgUserDir::Documents,
            "my pictures" | "pictures" | "pictureslibrary" => XdgUserDir::Pictures,
            "my music" | "music" | "musiclibrary" => XdgUserDir::Music,
            "my video" | "videos" | "videoslibrary" => XdgUserDir::Videos,
            "templates" => XdgUserDir::Templates,
            "public" => XdgUserDir::PublicShare,
            _ => return None,
        })
    }
}

/// The user folders `user-dirs.dirs` names, read from the user's configuration.
pub(super) fn read(home: &Path) -> Vec<(XdgUserDir, PathBuf)> {
    parse(&std::fs::read_to_string(xdg::config_home().join("user-dirs.dirs")).unwrap_or_default(), home)
}

/// The `XDG_<KEY>_DIR="$HOME/Folder"` lines of `user-dirs.dirs` with a known key and an absolute folder.
fn parse(text: &str, home: &Path) -> Vec<(XdgUserDir, PathBuf)> {
    let mut result = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        let Some((key, value)) = line.split_once('=') else { continue };
        let Some(key) = key.strip_prefix("XDG_").and_then(|k| k.strip_suffix("_DIR")) else { continue };
        let Some(dir) = XdgUserDir::ALL.into_iter().find(|d| d.key() == key) else { continue };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        if path.is_absolute() {
            result.push((dir, path));
        }
    }
    result
}
