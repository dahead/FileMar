//! A typed or pasted address read into a place, once, where it enters filemar: the address bar, the command
//! palette, "Copy to" / "Extract to" and the command line. `~` is the home folder, a `file:` URL its path, the name of
//! "This PC" the drives, a server address (`sftp://…`) and the virtual places' texts (`::Trash`) their places; a
//! relative path lies below the shown folder, also on a server or inside an archive. On Windows a drive without a
//! root (`C:`, `C:docs`) means that drive's root, as filemar keeps no current folder per drive.

use super::drive_rooted;
use super::file_url::file_url_path;
use crate::copy_path::PathStyle;
use filemar_fs::path::{Place, PlaceError, PlaceRules, RemotePath, ServerPath};
use std::path::{Component, Path, PathBuf};

/// What reading an address needs beyond its text.
pub struct AddressRules<'a> {
    /// The home folder `~` stands for; `None` when the system has none.
    pub home: Option<&'a Path>,
    /// The names "This PC" goes by, compared without case.
    pub this_pc: &'a [&'a str],
    /// How the system writes paths (`file:` URLs).
    pub style: PathStyle,
    /// How the system writes places (archives told from real folders, share lists).
    pub places: &'a dyn PlaceRules,
}

/// A typed address: a place of its own, or a path below the shown folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Place(Place),
    /// `docs`, `../x`; on Windows also a path with a root but no drive (`\x`, on the shown folder's drive).
    Relative(PathBuf),
}

/// Why a typed address names no place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressProblem {
    /// Nothing typed.
    Empty,
    /// `~` on a system without a home folder.
    NoHome,
    /// A relative path where no folder is shown to start from (a virtual place, the command palette).
    NoFolder,
    /// The text names no valid place (a server address, a tag name, …).
    Place(PlaceError),
}

impl Address {
    /// The address `text` names; quotes and blanks around it are dropped. No I/O.
    pub fn parse(text: &str, rules: &AddressRules) -> Result<Address, AddressProblem> {
        let text = text.trim().trim_matches('"');
        if text.is_empty() {
            return Err(AddressProblem::Empty);
        }
        let lower = text.to_lowercase();
        if rules.this_pc.iter().any(|name| name.to_lowercase() == lower) {
            return Ok(Address::Place(Place::ThisPc));
        }
        // Also the schemes only typed addresses use (`ssh://`, `scp://`, `ftpes://`).
        if let Some(remote) = RemotePath::parse_str(text) {
            return Ok(Address::Place(Place::Remote(remote)));
        }
        let path = match file_url_path(text, rules.style) {
            Some(path) => path,
            None => match rules.style {
                PathStyle::Windows => home_relative(&drive_rooted(text), rules.home)?,
                PathStyle::Unix => home_relative(text, rules.home)?,
            },
        };
        match Place::from_path(&path, rules.places) {
            Ok(Place::Folder(_) | Place::Archive(_)) if !path.is_absolute() => Ok(Address::Relative(path)),
            Ok(place) => Ok(Address::Place(place)),
            Err(e) => Err(AddressProblem::Place(e)),
        }
    }

    /// The text names a place of its own rather than continuing the one typed before it: pasted, it replaces the
    /// field's text (`C:\x`, `\\server`, `/x`, `~`, `sftp://…`, `::Trash`).
    pub fn starts_new_place(&self) -> bool {
        match self {
            Address::Place(_) => true,
            Address::Relative(path) => {
                path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_)))
            }
        }
    }

    /// The place this address leads to from `folder`, the shown place (`None` where no place is shown).
    pub fn place(self, folder: Option<&Place>, places: &dyn PlaceRules) -> Result<Place, AddressProblem> {
        let path = match self {
            Address::Place(place) => return Ok(place),
            Address::Relative(path) => path,
        };
        let Some(folder) = folder else { return Err(AddressProblem::NoFolder) };
        let local = |base: PathBuf| Place::from_path(&below(base, &path), places).map_err(AddressProblem::Place);
        match folder {
            Place::Folder(base) => local(base.to_path_buf()),
            Place::Archive(_) => local(folder.to_path()),
            Place::Remote(base) => {
                let typed = path.to_string_lossy().replace('\\', "/");
                let text = if path.has_root() { typed } else { format!("{}/{typed}", base.path) };
                Ok(Place::Remote(RemotePath { server: base.server.clone(), path: ServerPath::normalized(&text) }))
            }
            Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => Err(AddressProblem::NoFolder),
        }
    }
}

/// The place `text` leads to from `folder` ([`Address::parse`], then [`Address::place`]).
pub fn place_of(text: &str, folder: Option<&Place>, rules: &AddressRules) -> Result<Place, AddressProblem> {
    Address::parse(text, rules)?.place(folder, rules.places)
}

/// `text` as a path, `~` and `~/…` in the home folder.
fn home_relative(text: &str, home: Option<&Path>) -> Result<PathBuf, AddressProblem> {
    match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let home = home.ok_or(AddressProblem::NoHome)?;
            Ok(home.join(rest.trim_start_matches(['/', '\\'])))
        }
        _ => Ok(PathBuf::from(text)),
    }
}

/// `path` below `base`, its `.` parts dropped and its `..` parts stepping up (never above the root), as a shell's
/// `cd` reads them.
fn below(mut base: PathBuf, path: &Path) -> PathBuf {
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if base.parent().is_some() {
                    base.pop();
                }
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => base.push(c),
        }
    }
    base
}
