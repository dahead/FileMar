//! The lists the user manages in Settings → Pinned, Favorites and Bookmarks: which entries the navigation pane
//! leaves out (kept in the list), and the plain text files they are exported to and imported from (one path per
//! line).

use crate::paths::PathCase;
use serde::{Deserialize, Serialize};

/// A plugin's node among the favorites (API 0.9): its path as filemar keeps nodes (`chain::path`), its label and
/// the id of its node type, so the navigation pane shows it before its plugin is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FavoriteNode {
    pub path: String,
    pub label: String,
    pub node_type: String,
}

/// Adds `node` to `favorites` unless its path is there; true when it was added.
pub fn add_node(favorites: &mut Vec<FavoriteNode>, node: FavoriteNode) -> bool {
    if favorites.iter().any(|f| f.path == node.path) {
        return false;
    }
    favorites.push(node);
    true
}

/// Removes the node `path` from `favorites`; true when it was there.
pub fn remove_node(favorites: &mut Vec<FavoriteNode>, path: &str) -> bool {
    let before = favorites.len();
    favorites.retain(|f| f.path != path);
    favorites.len() != before
}

/// A list of the navigation pane the user manages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceList {
    Pinned,
    Favorites,
    Bookmarks,
}

/// Entries kept in their list but not shown in the navigation pane, per list (paths as stored).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HiddenPlaces {
    pub pinned: Vec<String>,
    pub favorites: Vec<String>,
    pub bookmarks: Vec<String>,
}

impl HiddenPlaces {
    fn list(&self, list: PlaceList) -> &Vec<String> {
        match list {
            PlaceList::Pinned => &self.pinned,
            PlaceList::Favorites => &self.favorites,
            PlaceList::Bookmarks => &self.bookmarks,
        }
    }

    fn list_mut(&mut self, list: PlaceList) -> &mut Vec<String> {
        match list {
            PlaceList::Pinned => &mut self.pinned,
            PlaceList::Favorites => &mut self.favorites,
            PlaceList::Bookmarks => &mut self.bookmarks,
        }
    }

    /// Whether the navigation pane leaves `path` of `list` out.
    pub fn is_hidden(&self, list: PlaceList, path: &str, case: PathCase) -> bool {
        self.list(list).iter().any(|p| case.eq(p, path))
    }

    /// Hides `path` of `list` in the navigation pane or shows it again (also when it leaves the list, so a
    /// later entry with the same path shows).
    pub fn set_hidden(&mut self, list: PlaceList, path: &str, hidden: bool, case: PathCase) {
        let entries = self.list_mut(list);
        entries.retain(|p| !case.eq(p, path));
        if hidden {
            entries.push(path.to_owned());
        }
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
    fn hidden_entries_are_per_list() {
        let mut hidden = HiddenPlaces::default();
        hidden.set_hidden(PlaceList::Favorites, "C:\\Data", true, CASE);
        assert!(hidden.is_hidden(PlaceList::Favorites, "c:\\data", CASE));
        assert!(!hidden.is_hidden(PlaceList::Pinned, "C:\\Data", CASE));
        hidden.set_hidden(PlaceList::Favorites, "c:\\DATA", false, CASE);
        assert!(hidden.favorites.is_empty());
    }

    #[test]
    fn hiding_twice_keeps_one_entry() {
        let mut hidden = HiddenPlaces::default();
        hidden.set_hidden(PlaceList::Pinned, "/a", true, CASE);
        hidden.set_hidden(PlaceList::Pinned, "/A", true, CASE);
        assert_eq!(hidden.pinned, ["/A"]);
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
