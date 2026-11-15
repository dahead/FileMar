//! The favorites: one list of folders and files the navigation pane shows under "Favorites" (Settings →
//! Favorites manages it). Entries can be left out of the pane (kept in the list), and the list is exported to and
//! imported from a plain text file (one path per line).

use crate::paths::PathCase;
use serde::{Deserialize, Serialize};

/// One favorite: a folder is stored as its path, a file as `{ file = "path" }`, so the navigation pane knows the
/// kind without asking the file system.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Favorite {
    Folder(String),
    File { file: String },
}

impl Favorite {
    pub fn new(path: &str, is_file: bool) -> Self {
        if is_file { Favorite::File { file: path.to_owned() } } else { Favorite::Folder(path.to_owned()) }
    }

    pub fn path(&self) -> &str {
        match self {
            Favorite::Folder(path) | Favorite::File { file: path } => path,
        }
    }

    pub fn is_file(&self) -> bool {
        matches!(self, Favorite::File { .. })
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

#[cfg(test)]
mod tests {
    use super::*;

    const CASE: PathCase = PathCase::Insensitive;

    #[test]
    fn hiding_twice_keeps_one_entry_and_showing_removes_it() {
        let mut hidden = Vec::new();
        set_hidden(&mut hidden, "C:\\Data", true, CASE);
        set_hidden(&mut hidden, "c:\\DATA", true, CASE);
        assert_eq!(hidden, ["c:\\DATA"]);
        assert!(is_hidden(&hidden, "C:\\data", CASE));
        set_hidden(&mut hidden, "C:\\Data", false, CASE);
        assert!(hidden.is_empty());
    }

    #[test]
    fn a_path_is_a_favorite_once() {
        let mut list = vec![Favorite::new("/a", false)];
        assert!(!list.add(Favorite::new("/A", true), CASE));
        assert!(list.add(Favorite::new("/b.txt", true), CASE));
        assert!(list.move_to(1, 0));
        assert_eq!(list[0].path(), "/b.txt");
        assert!(list.remove_path("/B.TXT", CASE));
        assert_eq!(list, [Favorite::new("/a", false)]);
    }

    #[test]
    fn folders_are_plain_paths_and_files_are_marked() {
        #[derive(Serialize, Deserialize, PartialEq, Debug)]
        struct Holder {
            favorites: Vec<Favorite>,
        }
        let holder = Holder { favorites: vec![Favorite::new("/home/me", false), Favorite::new("/a.txt", true)] };
        let text = toml::to_string(&holder).unwrap();
        assert!(text.contains("\"/home/me\""), "{text}");
        assert_eq!(toml::from_str::<Holder>(&text).unwrap(), holder);
        let old: Holder = toml::from_str("favorites = [\"/x\"]").unwrap();
        assert_eq!(old.favorites, [Favorite::new("/x", false)]);
    }

    #[test]
    fn path_lists_skip_blank_lines_comments_and_quotes() {
        let text = "# filemar favorites\r\n/home/me\n\n  \"/srv/data files\"  \n#/old\nC:\\Users\\me\n";
        assert_eq!(parse_path_list(text), ["/home/me", "/srv/data files", "C:\\Users\\me"]);
    }

    #[test]
    fn exported_lists_read_back() {
        let paths = ["/a", "/b c"];
        assert_eq!(parse_path_list(&format_path_list(paths)), paths);
    }
}
