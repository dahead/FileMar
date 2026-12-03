//! The favorites: one list of folders and files the navigation pane shows under "Favorites" (Settings →
//! Favorites manages it). Entries can be left out of the pane (kept in the list), and the list is exported to and
//! imported from a plain text file (one path per line).

use filemar_fs::listing::ItemKind;
use filemar_fs::path::PathCase;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

filemar_fs::serial_type!(
    /// A favorite while the app runs (not stored: made when the settings are read).
    pub FavoriteId
);

/// One favorite: a folder is stored as its path, a file as `{ file = "path" }`, so the navigation pane knows the
/// kind without asking the file system.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Target", into = "Target")]
pub struct Favorite {
    id: FavoriteId,
    target: Target,
}

/// What a favorite points to, in its stored form.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum Target {
    Folder(String),
    File { file: String },
}

impl Target {
    fn new(path: &str, kind: ItemKind) -> Target {
        if kind.is_folder() { Target::Folder(path.to_owned()) } else { Target::File { file: path.to_owned() } }
    }
}

impl From<Target> for Favorite {
    fn from(target: Target) -> Favorite {
        Favorite { id: FavoriteId::new(), target }
    }
}

impl From<Favorite> for Target {
    fn from(favorite: Favorite) -> Target {
        favorite.target
    }
}

impl Favorite {
    /// The favorite for an item of kind `kind` at `path`: a folder or a link to one is a folder, the rest a file.
    pub fn new(path: &str, kind: ItemKind) -> Self {
        Target::new(path, kind).into()
    }

    pub fn id(&self) -> FavoriteId {
        self.id
    }

    pub fn kind(&self) -> ItemKind {
        match self.target {
            Target::Folder(_) => ItemKind::Folder,
            Target::File { .. } => ItemKind::File,
        }
    }

    pub fn path(&self) -> &str {
        match &self.target {
            Target::Folder(path) | Target::File { file: path } => path,
        }
    }

    pub fn is_file(&self) -> bool {
        matches!(self.target, Target::File { .. })
    }

    /// The same favorite (same id and kind) at `path`.
    fn moved_to(&mut self, path: &str) {
        self.target = Target::new(path, self.kind());
    }
}

/// The ordered list of favorites: no path twice, can be reordered.
pub trait Favorites {
    fn contains_path(&self, path: &str, case: PathCase) -> bool;
    /// Adds `favorite` at the end unless its path is in the list already; returns whether it was added.
    fn add(&mut self, favorite: Favorite, case: PathCase) -> bool;
    /// Removes the entry of `path`; returns whether there was one.
    fn remove_path(&mut self, path: &str, case: PathCase) -> bool;
    /// Moves the entry at `from` to position `to` (the entries between shift by one, drag and drop); false when
    /// either is out of range or they are the same.
    fn move_to(&mut self, from: usize, to: usize) -> bool;
}

impl Favorites for Vec<Favorite> {
    fn contains_path(&self, path: &str, case: PathCase) -> bool {
        self.iter().any(|f| case.eq(f.path(), path))
    }

    fn add(&mut self, favorite: Favorite, case: PathCase) -> bool {
        if self.contains_path(favorite.path(), case) {
            return false;
        }
        self.push(favorite);
        true
    }

    fn remove_path(&mut self, path: &str, case: PathCase) -> bool {
        let before = self.len();
        self.retain(|f| !case.eq(f.path(), path));
        self.len() != before
    }

    fn move_to(&mut self, from: usize, to: usize) -> bool {
        if from >= self.len() || to >= self.len() || from == to {
            return false;
        }
        let item = self.remove(from);
        self.insert(to, item);
        true
    }
}

/// Whether `path` is among the favorites the navigation pane leaves out (`hidden`: their paths as stored).
pub fn is_hidden(hidden: &[String], path: &str, case: PathCase) -> bool {
    hidden.iter().any(|p| case.eq(p, path))
}

/// Leaves `path` out of the navigation pane or shows it again (also when it leaves the list, so a later entry with
/// the same path shows).
pub fn set_hidden(hidden: &mut Vec<String>, path: &str, hide: bool, case: PathCase) {
    hidden.retain(|p| !case.eq(p, path));
    if hide {
        hidden.push(path.to_owned());
    }
}

/// A folder or file was renamed or moved from `from` to `to`: the favorites at or below `from` (and their entries
/// left out of the navigation pane) follow it. Returns whether any changed.
pub fn follow_move(favorites: &mut [Favorite], hidden: &mut [String], from: &Path, to: &Path, case: PathCase) -> bool {
    let depth = from.components().count();
    let moved = |path: &str| {
        let path = Path::new(path);
        case.is_under(path, from).then(|| to.join(path.components().skip(depth).collect::<PathBuf>()))
    };
    let mut changed = false;
    for favorite in favorites.iter_mut() {
        if let Some(new) = moved(favorite.path()) {
            favorite.moved_to(&new.to_string_lossy());
            changed = true;
        }
    }
    for path in hidden.iter_mut() {
        if let Some(new) = moved(path) {
            *path = new.to_string_lossy().into_owned();
            changed = true;
        }
    }
    changed
}

/// The paths of an exported list: one per line; blank lines and lines starting with `#` are skipped, surrounding
/// white space and quotes are removed.
pub fn parse_path_list(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let unquoted = line.strip_prefix('"').and_then(|l| l.strip_suffix('"')).unwrap_or(line);
            unquoted.trim().to_owned()
        })
        .filter(|path| !path.is_empty())
        .collect()
}

/// The text file of an exported list: one path per line.
pub fn format_path_list<'a>(paths: impl IntoIterator<Item = &'a str>) -> String {
    let mut text = String::new();
    for path in paths {
        text.push_str(path);
        text.push('\n');
    }
    text
}
