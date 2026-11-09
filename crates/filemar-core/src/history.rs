//! Navigation history per tab (back / forward), recent folders and ordered folder lists (favorites, pinned).

use crate::paths::PathCase;
use serde::{Deserialize, Serialize};

/// Most recent entries kept per direction.
const MAX_HISTORY: usize = 100;
/// Recent folders kept.
pub const MAX_RECENT: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// Most recent last.
    pub back: Vec<String>,
    /// Next forward step last.
    pub forward: Vec<String>,
}

impl History {
    /// Records leaving `from` for `to`. Navigating to the same folder records nothing.
    pub fn navigated(&mut self, from: &str, to: &str, case: PathCase) {
        if from.is_empty() || case.eq(from, to) {
            return;
        }
        self.back.push(from.to_owned());
        if self.back.len() > MAX_HISTORY {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    /// Target of "Back" from `current`, or `None`. If loading the target fails, call [`History::undo_back`].
    pub fn go_back(&mut self, current: &str) -> Option<String> {
        let target = self.back.pop()?;
        self.forward.push(current.to_owned());
        Some(target)
    }

    pub fn go_forward(&mut self, current: &str) -> Option<String> {
        let target = self.forward.pop()?;
        self.back.push(current.to_owned());
        Some(target)
    }

    /// Reverts a `go_back` whose target could not be opened.
    pub fn undo_back(&mut self, target: String) {
        self.forward.pop();
        self.back.push(target);
    }

    /// Reverts a `go_forward` whose target could not be opened.
    pub fn undo_forward(&mut self, target: String) {
        self.back.pop();
        self.forward.push(target);
    }
}

/// Recently visited folders, newest first, without duplicates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RecentFolders(pub Vec<String>);

impl RecentFolders {
    pub fn visit(&mut self, path: &str, case: PathCase) {
        self.0.retain(|p| !case.eq(p, path));
        self.0.insert(0, path.to_owned());
        self.0.truncate(MAX_RECENT);
    }

    /// Up to `n` entries, without `current`.
    pub fn menu<'a>(&'a self, current: &'a str, n: usize, case: PathCase) -> impl Iterator<Item = &'a str> {
        self.0.iter().map(String::as_str).filter(move |p| !case.eq(p, current)).take(n)
    }
}

/// Ordered list of folders (favorites, pinned): no duplicates, can be reordered.
pub trait FolderList {
    fn add_folder(&mut self, path: &str, case: PathCase) -> bool;
    fn remove_folder(&mut self, path: &str, case: PathCase) -> bool;
    /// Moves an entry up (`-1`) or down (`+1`); returns false at the ends.
    fn move_folder(&mut self, index: usize, delta: isize) -> bool;
    /// Moves the entry at `from` to position `to` (the entries between shift by one, drag and drop); false when
    /// either is out of range or they are the same.
    fn move_to(&mut self, from: usize, to: usize) -> bool;
}

impl FolderList for Vec<String> {
    fn add_folder(&mut self, path: &str, case: PathCase) -> bool {
        if self.iter().any(|p| case.eq(p, path)) {
            return false;
        }
        self.push(path.to_owned());
        true
    }

    fn remove_folder(&mut self, path: &str, case: PathCase) -> bool {
        let before = self.len();
        self.retain(|p| !case.eq(p, path));
        self.len() != before
    }

    fn move_folder(&mut self, index: usize, delta: isize) -> bool {
        let Some(target) = index.checked_add_signed(delta).filter(|&t| t < self.len()) else { return false };
        if index >= self.len() {
            return false;
        }
        self.swap(index, target);
        true
    }

    fn move_to(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.len() || to >= self.len() {
            return false;
        }
        let entry = self.remove(from);
        self.insert(to, entry);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASE: PathCase = PathCase::Insensitive;

    #[test]
    fn back_and_forward() {
        let mut h = History::default();
        h.navigated("/a", "/b", CASE);
        h.navigated("/b", "/c", CASE);
        h.navigated("/c", "/C", CASE);
        assert_eq!(h.back, ["/a", "/b"]);
        assert_eq!(h.go_back("/c").as_deref(), Some("/b"));
        assert_eq!(h.go_forward("/b").as_deref(), Some("/c"));
        assert_eq!(h.go_back("/c").as_deref(), Some("/b"));
        h.navigated("/b", "/x", CASE);
        assert!(h.forward.is_empty(), "a new navigation clears forward");
        let target = h.go_back("/x").unwrap();
        h.undo_back(target);
        assert_eq!(h.back, ["/a", "/b"]);
        assert!(h.forward.is_empty());
    }

    #[test]
    fn recent_folders() {
        let mut r = RecentFolders::default();
        for p in ["/a", "/b", "/A"] {
            r.visit(p, CASE);
        }
        assert_eq!(r.0, ["/A", "/b"]);
        assert_eq!(r.menu("/a", 20, CASE).collect::<Vec<_>>(), ["/b"]);
        for i in 0..60 {
            r.visit(&format!("/{i}"), CASE);
        }
        assert_eq!(r.0.len(), MAX_RECENT);
    }

    #[test]
    fn folder_lists() {
        let mut f: Vec<String> = Vec::new();
        assert!(f.add_folder("/a", CASE));
        assert!(!f.add_folder("/A", CASE));
        f.add_folder("/b", CASE);
        assert!(f.move_folder(1, -1));
        assert_eq!(f, ["/b", "/a"]);
        assert!(!f.move_folder(0, -1));
        assert!(f.remove_folder("/B", CASE));
        assert_eq!(f, ["/a"]);
    }

    #[test]
    fn move_to_shifts_the_entries_between() {
        let mut f: Vec<String> = ["/a", "/b", "/c", "/d"].map(String::from).to_vec();
        assert!(f.move_to(0, 2));
        assert_eq!(f, ["/b", "/c", "/a", "/d"]);
        assert!(f.move_to(3, 0));
        assert_eq!(f, ["/d", "/b", "/c", "/a"]);
        assert!(!f.move_to(1, 1));
        assert!(!f.move_to(0, 4));
    }
}
