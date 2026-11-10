//! Selecting for plugins (API 0.5 `select`): by full path, by name pattern, all, none or inverted, in the modes of
//! [`SelectMode`]. A request that arrives while the list is loading waits for the load (so a plugin can navigate
//! and select right away) and is answered then.
//!
//! Matching paths allocates nothing per item: in a real folder the requested paths below the list's folder are
//! reduced to their names and compared with the listing's names; elsewhere (virtual folders, the trash, search
//! results) the items' real paths are compared, borrowed where the list stores them.

use super::FileList;
use super::selection::SelectMode;
use filemar_core::listing::filter::NamePatterns;
use filemar_core::paths::{CaseKey, PathCase};
use filemar_core::virtual_folder;
use gpui::Context;
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// What a plugin selects (`SELECT_PATHS` … `SELECT_PATTERN`).
pub enum SelectWhat {
    /// Full paths, also in virtual folders and search results.
    Paths(Vec<String>),
    All,
    None,
    Invert,
    /// `;`-separated name patterns (`*.jpg;*.png`).
    Pattern(String),
}

pub struct SelectRequest {
    pub mode: SelectMode,
    pub what: SelectWhat,
    /// Full path of the item to focus and scroll to; empty: the focus stays (`Replace`: the first matched item).
    pub focus: String,
}

/// Receives the outcome of a request: the number of matched items, `None` when the list shows another folder or
/// is gone. Dropping it unanswered (the list was closed) answers `None`.
pub struct SelectAnswer(Option<Box<dyn FnOnce(Option<u64>)>>);

impl SelectAnswer {
    pub fn new(answer: impl FnOnce(Option<u64>) + 'static) -> Self {
        SelectAnswer(Some(Box::new(answer)))
    }

    fn send(mut self, matched: Option<u64>) {
        if let Some(answer) = self.0.take() {
            answer(matched);
        }
    }
}

impl Drop for SelectAnswer {
    fn drop(&mut self) {
        if let Some(answer) = self.0.take() {
            answer(None);
        }
    }
}

/// A request waiting for the list's load.
pub(super) struct PendingSelect {
    folder: String,
    request: SelectRequest,
    answer: SelectAnswer,
}

impl FileList {
    /// Selects for a plugin if the list shows (or is navigating to) `folder` (empty: whatever it shows); answers
    /// once the list is loaded. A list dropped for the memory budget is read again for it.
    pub fn plugin_select(
        &mut self,
        folder: String,
        request: SelectRequest,
        answer: SelectAnswer,
        cx: &mut Context<Self>,
    ) {
        if !self.shows_folder(&folder) {
            return answer.send(None);
        }
        if self.is_unloaded() {
            self.reload_unloaded();
        }
        if self.loader.is_some() {
            self.pending_selects.push(PendingSelect { folder, request, answer });
            return;
        }
        answer.send(Some(self.select_for_plugin(&request, cx)));
    }

    /// The load is done: answers the requests that waited for it.
    pub(super) fn answer_pending_selects(&mut self, cx: &mut Context<Self>) {
        for pending in std::mem::take(&mut self.pending_selects) {
            let matched = self.shows_folder(&pending.folder).then(|| self.select_for_plugin(&pending.request, cx));
            pending.answer.send(matched);
        }
    }

    fn shows_folder(&self, folder: &str) -> bool {
        let case = self.platform.path_case();
        folder.is_empty() || case.path_key(Path::new(folder)) == case.path_key(&self.folder)
    }

    /// Applies `request` to the shown items; the number of matched items.
    fn select_for_plugin(&mut self, request: &SelectRequest, cx: &mut Context<Self>) -> u64 {
        let mode = request.mode;
        let (matched, first) = match &request.what {
            SelectWhat::Paths(paths) => {
                let items = self.items_at(paths);
                self.sel.apply(mode, items)
            }
            SelectWhat::All => self.sel.apply(mode, self.view.iter().copied()),
            SelectWhat::None => {
                self.sel.clear();
                (0, None)
            }
            SelectWhat::Invert => {
                self.sel.invert(&self.view);
                (self.view.len() as u64, None)
            }
            SelectWhat::Pattern(pattern) => match NamePatterns::new(pattern) {
                Some(p) => {
                    let listing = &self.listing;
                    self.sel.apply(mode, self.view.iter().copied().filter(|&i| p.matches(listing.lower(i as usize))))
                }
                None => self.sel.apply(mode, []),
            },
        };
        let focus = if request.focus.is_empty() {
            first.filter(|_| mode == SelectMode::Replace)
        } else {
            self.items_at(std::slice::from_ref(&request.focus)).first().copied()
        };
        if focus.is_some() {
            (self.sel.cursor, self.sel.anchor, self.scroll.to_item) = (focus, focus, focus);
        }
        cx.notify();
        matched
    }

    /// The shown items with these full paths, in view order (paths not shown are left out).
    pub(super) fn items_at(&self, paths: &[String]) -> Vec<u32> {
        let wanted: Vec<Cow<str>> = paths.iter().map(|p| trim_separators(p)).collect();
        let shown = if self.search.is_none() && !virtual_folder::is_virtual(&self.folder) {
            Shown::Folder(&self.folder)
        } else {
            Shown::Elsewhere { named_like_files: !virtual_folder::is_this_pc(&self.folder) }
        };
        let matcher = PathMatcher::new(self.platform.path_case(), &wanted, shown);
        let matches = |i: usize| {
            let stored = self.trash_entry(i).map(|e| e.real.as_path()).or_else(|| self.real_path(i));
            matcher.matches(self.listing.name(i), stored, || self.item_path(i))
        };
        self.view.iter().copied().filter(|&i| matches(i as usize)).collect()
    }
}

/// Where the items a [`PathMatcher`] looks at are.
enum Shown<'p> {
    /// All directly in this real folder, named like their files.
    Folder(&'p Path),
    /// Anywhere (search hits, virtual folders, the trash); `named_like_files`: an item without a stored path is
    /// named like its file ("This PC" names drives by their roots).
    Elsewhere { named_like_files: bool },
}

/// Matches items against requested full paths without an allocation per item.
struct PathMatcher<'a> {
    case: PathCase,
    /// The full paths; empty in a real folder (the names suffice there).
    full: HashSet<CaseKey<'a>>,
    /// Their names; in a real folder only those of paths directly below it. `None`: names say nothing.
    names: Option<HashSet<CaseKey<'a>>>,
}

impl<'a> PathMatcher<'a> {
    fn new(case: PathCase, wanted: &'a [Cow<'a, str>], shown: Shown) -> Self {
        let named = |p: &'a Cow<'a, str>| split(p).map(|(parent, name)| (parent, CaseKey::new(case, name)));
        match shown {
            Shown::Folder(folder) => {
                let folder = case.path_key(folder);
                let names = wanted
                    .iter()
                    .filter_map(named)
                    .filter(|(parent, _)| case.path_key(Path::new(parent)) == folder)
                    .map(|(_, name)| name)
                    .collect();
                PathMatcher { case, full: HashSet::new(), names: Some(names) }
            }
            Shown::Elsewhere { named_like_files } => PathMatcher {
                case,
                full: wanted.iter().map(|p| CaseKey::new(case, p)).collect(),
                names: named_like_files.then(|| wanted.iter().filter_map(named).map(|(_, name)| name).collect()),
            },
        }
    }

    /// Whether an item is one of the paths: by its `name`, the real path the list `stored` for it, or else its
    /// path (built only when its name was asked for).
    fn matches(&self, name: &str, stored: Option<&Path>, path: impl FnOnce() -> PathBuf) -> bool {
        let case = self.case;
        if self.full.is_empty() {
            return self.names.as_ref().is_some_and(|n| n.contains(&CaseKey::new(case, name)));
        }
        if let Some(stored) = stored {
            return self.full.contains(&CaseKey::new(case, &stored.to_string_lossy()));
        }
        if self.names.as_ref().is_some_and(|n| !n.contains(&CaseKey::new(case, name))) {
            return false;
        }
        self.full.contains(&CaseKey::new(case, &path().to_string_lossy()))
    }
}
/// `path` without trailing separators (a root keeps its own).
fn trim_separators(path: &str) -> Cow<'_, str> {
    let ends = path.len() > 1 && path.ends_with(std::path::is_separator);
    if ends {
        Cow::Owned(filemar_core::paths::trim_trailing_separator(Path::new(path)).to_string_lossy().into_owned())
    } else {
        Cow::Borrowed(path)
    }
}

/// The parent folder and the name of a full path; `None` for a root.
fn split(path: &str) -> Option<(&str, &str)> {
    let p = Path::new(path);
    let name = p.file_name()?.to_str()?;
    let parent = p.parent()?.to_str()?;
    Some((parent, name))
}

#[cfg(test)]
mod tests {
    use super::{PathCase, PathMatcher, Shown, trim_separators};
    use std::borrow::Cow;
    use std::path::{Path, PathBuf};

    fn wanted(paths: &[&'static str]) -> Vec<Cow<'static, str>> {
        paths.iter().map(|p| trim_separators(p)).collect()
    }

    fn unused() -> PathBuf {
        panic!("the path must not be built")
    }

    #[test]
    fn a_real_folder_matches_names_of_paths_directly_below_it() {
        let paths = wanted(&["/data/a.txt", "/data/sub/b.txt", "/other/c.txt", "/data/d/"]);
        let m = PathMatcher::new(PathCase::Sensitive, &paths, Shown::Folder(Path::new("/data/")));
        assert!(m.matches("a.txt", None, unused));
        assert!(m.matches("d", None, unused));
        assert!(!m.matches("A.txt", None, unused));
        assert!(!m.matches("b.txt", None, unused));
        assert!(!m.matches("c.txt", None, unused));
    }

    #[test]
    fn insensitive_paths_ignore_case() {
        let paths = wanted(&["/DATA/Ä.txt"]);
        let m = PathMatcher::new(PathCase::Insensitive, &paths, Shown::Folder(Path::new("/data")));
        assert!(m.matches("ä.TXT", None, unused));
        let m = PathMatcher::new(PathCase::Insensitive, &paths, Shown::Elsewhere { named_like_files: true });
        assert!(m.matches("x", Some(Path::new("/data/ä.txt")), unused));
    }

    #[test]
    fn stored_paths_decide_in_virtual_folders() {
        let paths = wanted(&["/a/same.txt", "/c/other.txt"]);
        let m = PathMatcher::new(PathCase::Sensitive, &paths, Shown::Elsewhere { named_like_files: true });
        assert!(m.matches("same.txt", Some(Path::new("/a/same.txt")), unused));
        assert!(!m.matches("same.txt", Some(Path::new("/b/same.txt")), unused));
        assert!(m.matches("shown under another name", Some(Path::new("/c/other.txt")), unused));
    }

    #[test]
    fn search_hits_build_paths_only_for_wanted_names() {
        let paths = wanted(&["/a/sub/hit.txt"]);
        let m = PathMatcher::new(PathCase::Sensitive, &paths, Shown::Elsewhere { named_like_files: true });
        assert!(!m.matches("miss.txt", None, unused));
        assert!(m.matches("hit.txt", None, || PathBuf::from("/a/sub/hit.txt")));
        assert!(!m.matches("hit.txt", None, || PathBuf::from("/a/hit.txt")));
    }

    #[test]
    fn roots_match_where_items_are_not_named_like_files() {
        let paths = wanted(&["/"]);
        let m = PathMatcher::new(PathCase::Sensitive, &paths, Shown::Elsewhere { named_like_files: false });
        assert!(m.matches("/", None, || PathBuf::from("/")));
    }
}
