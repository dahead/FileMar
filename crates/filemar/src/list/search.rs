//! Search results in the list: searching the shown folder's subfolders by name (Ctrl+Shift+F) or by content
//! (Ctrl+Shift+I) replaces the items with the hits, streamed from a worker (`search_worker.rs`). Every hit keeps
//! its folder (the "Folder" column) and, for the full-text search, its first matching line (the "Match" column).
//! Leaving the search shows the folder again (from the list's cache, at once). A saved search's view
//! (`saved_view.rs`) shows the same kind of results, searched below the saved search's folder.

use super::FileList;
use super::search_worker::{self, Job, Msg};
use filemar_fs::control::Control;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::Place;
use filemar_fs::search::SavedSearch;
use filemar_fs::search::SearchOptions;
use gpui::Context;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// What the search box does with its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    /// Filter the shown folder (live, per keystroke).
    #[default]
    Folder,
    /// Find items by name in all subfolders.
    Subfolders,
    /// Find files containing the text in all subfolders.
    Contents,
}

impl Scope {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Scope::Folder => filemar_i18n::t("common.this_folder"),
            Scope::Subfolders => filemar_i18n::t("common.subfolders"),
            Scope::Contents => filemar_i18n::t("list.file_contents"),
        }
    }
}

/// The search results shown by a list.
pub(super) struct Results {
    pub(crate) scope: Scope,
    pub(crate) query: String,
    /// The folder searched below (the shown folder, or a saved search's folder): a local folder lends the hits'
    /// paths to the system.
    pub(crate) root: Place,
    /// The saved search these are the results of, as it was when the search started.
    pub(crate) saved: Option<Box<SavedSearch>>,
    /// The folder the running search is in.
    pub(crate) current: Option<PathBuf>,
    /// Folders of the hits, relative to the searched folder ("" = the folder itself).
    pub(crate) dirs: Vec<String>,
    /// Folder id per item.
    pub(crate) item_dir: ItemVec<u32>,
    /// First matching line per item ("12: text"); empty for a search by name.
    pub(crate) matches: ItemVec<String>,
    rx: Option<Receiver<Msg>>,
    control: Control,
    pub(crate) started: Instant,
    pub(crate) elapsed: Option<Duration>,
}

impl Drop for Results {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl Results {
    pub(super) fn is_running(&self) -> bool {
        self.rx.is_some()
    }
}

impl FileList {
    pub(crate) fn search_scope(&self) -> Option<Scope> {
        self.search.as_ref().map(|r| r.scope)
    }

    /// How long the finished search took.
    pub(crate) fn search_elapsed(&self) -> Option<Duration> {
        self.search.as_ref().and_then(|r| r.elapsed)
    }

    pub(crate) fn is_search_running(&self) -> bool {
        self.info().is_search_running()
    }

    /// The folder the running search is in, for the text beside the hit count: below the searched folder relative
    /// to it (its own name for the folder itself).
    pub(crate) fn search_location(&self) -> Option<String> {
        let r = self.search.as_ref()?;
        let current = r.current.as_deref()?;
        let shown = match current.strip_prefix(r.root.path()) {
            Ok(rel) if !rel.as_os_str().is_empty() => rel.to_string_lossy(),
            _ => current.file_name().map_or_else(|| current.to_string_lossy(), |n| n.to_string_lossy()),
        };
        Some(shown.into_owned())
    }

    /// Starts (or restarts) a search below the shown folder; an empty query leaves the search.
    pub(crate) fn start_search(&mut self, scope: Scope, query: &str, cx: &mut Context<Self>) {
        if scope == Scope::Folder || query.trim().is_empty() {
            self.leave_search(cx);
            return;
        }
        self.run_search(scope, query);
        self.watch_folder(cx);
        cx.notify();
    }

    /// Starts a search for a non-empty query (hidden items as shown in the list).
    pub(super) fn run_search(&mut self, scope: Scope, query: &str) {
        if self.is_remote() {
            // Searching reads every folder and file below: not over a server connection (the filter works there).
            self.browsing.set_message(filemar_i18n::t("list.search_not_on_server").into(), true);
            return;
        }
        if self.search.is_none() {
            // Keep the folder's items in the cache, so leaving the search shows them at once.
            let folder = self.core.folder().to_path_buf();
            self.stash();
            self.core.set_folder(folder);
        }
        // Names below the folder are always searched recursively (this folder alone is filtered instead).
        let recursive = scope != Scope::Contents || self.find.recursive;
        let options =
            SearchOptions { include_hidden: self.core.shown().show_hidden(), recursive, ..Default::default() };
        let job = match scope {
            Scope::Contents => Job::Contents(query.to_owned()),
            _ => Job::Names(query.to_owned()),
        };
        let root = self.core.place().clone();
        self.begin_results(scope, query, root, None, job, options);
    }

    /// Starts the search of the saved search `saved` (the list shows its view).
    pub(super) fn run_saved(&mut self, saved: SavedSearch) {
        let scope = if saved.content.trim().is_empty() { Scope::Subfolders } else { Scope::Contents };
        let options = SearchOptions { include_hidden: saved.hidden, recursive: saved.subfolders, ..Default::default() };
        let root = crate::archive::place(PathBuf::from(&saved.folder));
        let saved = Box::new(saved);
        let job = Job::Saved(saved.clone());
        self.begin_results(scope, "", root, Some(saved), job, options);
    }

    /// Empties the list and starts `job` below `root` on a worker; the hits stream in ([`Self::receive_search`]).
    fn begin_results(
        &mut self,
        scope: Scope,
        query: &str,
        root: Place,
        saved: Option<Box<SavedSearch>>,
        job: Job,
        options: SearchOptions,
    ) {
        // The read stops; the error and the message go.
        self.browsing.clear();
        self.take_listing();
        self.core.content_mut().reset_names();
        self.core.shown_mut().order_mut().clear();
        self.core.shown_mut().view_mut().clear();
        self.core.sel_mut().reset(0);
        self.rename = None;
        // Keyed by the indices of the folder's items, not of the hits.
        self.colors = Default::default();
        self.core.content_mut().new_load();
        self.core.viewport_mut().scroll_mut().reset_to = Some(super::geom::V2::ZERO);
        let control = Control::new();
        let (tx, rx) = channel();
        search_worker::spawn(self, root.path().to_path_buf(), job, options, control.clone(), tx);
        self.search = Some(Results {
            scope,
            query: query.to_owned(),
            root,
            saved,
            current: None,
            dirs: Vec::new(),
            item_dir: ItemVec::new(),
            matches: ItemVec::new(),
            rx: Some(rx),
            control,
            started: Instant::now(),
            elapsed: None,
        });
    }

    /// Shows the folder again instead of the search results (from the cache, at once); the search box keeps its text.
    pub(crate) fn leave_search(&mut self, cx: &mut Context<Self>) {
        // A saved search's view is its results: the search box only filters them.
        if self.search.is_none() || self.in_saved_search() {
            return;
        }
        let find = std::mem::take(&mut self.find);
        let folder = self.core.folder().to_path_buf();
        self.show_folder(folder, cx);
        self.find = find;
        self.rebuild_view();
    }

    /// Stops a running search, keeping the hits found so far.
    pub(crate) fn stop_search(&mut self) {
        if let Some(r) = &mut self.search {
            r.control.cancel();
        }
    }

    /// Takes the hits found since the last call; returns whether anything changed.
    pub(super) fn receive_search(&mut self) -> bool {
        let Some(r) = &mut self.search else { return false };
        let Some(rx) = &r.rx else { return false };
        let mut changed = false;
        let first_new = self.core.listing().len();
        loop {
            match rx.try_recv() {
                Ok(Msg::Hits(batch)) => {
                    let batch = *batch;
                    self.core.content_mut().listing_mut().append(batch.listing);
                    r.dirs.extend(batch.new_dirs);
                    r.item_dir.append(batch.item_dir);
                    r.matches.append(batch.matches);
                    let len = self.core.listing().len();
                    self.core.sel_mut().resize(len);
                    changed = true;
                }
                Ok(Msg::Folder(folder)) => {
                    r.current = Some(folder);
                    changed = true;
                }
                Ok(Msg::Done) | Err(TryRecvError::Disconnected) => {
                    r.rx = None;
                    r.current = None;
                    r.elapsed = Some(r.started.elapsed());
                    changed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        if first_new < self.core.listing().len() {
            // The new hits are sorted on their own and merged in: sorting all hits again for every batch made a
            // long search quadratic on the UI thread.
            let mut new: Vec<ItemIx> = self.core.listing().ixs().skip(first_new).collect();
            let (sort, folders) = (self.core.shown().sort(), self.core.shown().folders());
            filemar_fs::listing::sort_indices(self.core.listing(), &mut new, sort, folders);
            let p = self.core.parts();
            filemar_fs::listing::merge_sorted(p.content.listing(), p.shown.order_mut(), &new, sort, folders);
            self.rebuild_view();
        }
        changed
    }

    /// Full path of item `i`: search hits lie in subfolders.
    pub(super) fn item_path(&self, i: ItemIx) -> PathBuf {
        self.info().item_path(&self.core, i)
    }

    /// Folder of item `i`.
    pub(super) fn item_folder(&self, i: ItemIx) -> PathBuf {
        self.info().item_folder(&self.core, i)
    }

    /// Text of the "Folder" column: the searched folder's name plus the relative folder.
    pub(super) fn result_folder(&self, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(parent) = self.trash_entry(i).and_then(|e| e.original.parent()) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        if let Some(parent) = self.tagged_path(i).and_then(|p| p.as_path().parent()) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        let Some(r) = &self.search else { return };
        let root = r.root.path();
        out.push_str(&root.file_name().map_or_else(|| root.to_string_lossy(), |n| n.to_string_lossy()));
        let dir = &r.dirs[r.item_dir[i] as usize];
        if !dir.is_empty() {
            out.push(std::path::MAIN_SEPARATOR);
            out.push_str(dir);
        }
    }

    pub(super) fn result_match(&self, i: ItemIx) -> &str {
        self.search.as_ref().and_then(|r| r.matches.get(i)).map_or("", String::as_str)
    }
}
