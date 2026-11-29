//! Search results in the list: searching the shown folder's subfolders by name (Ctrl+Shift+F) or by content
//! (Ctrl+Shift+I) replaces the items with the hits ([`Results`]), streamed from a worker (`search_worker.rs`).
//! Leaving the search shows the folder again (from the list's cache, at once). A saved search's view
//! (`saved_view.rs`) shows the same kind of results, searched below the saved search's folder.

use super::search_worker::{self, Job};
use super::{Results, Scope};
use crate::list::FileList;
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::search::SavedSearch;
use filemar_fs::search::SearchOptions;
use gpui::Context;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

impl FileList {
    pub(crate) fn search_scope(&self) -> Option<Scope> {
        self.finding.results().map(Results::scope)
    }

    /// How long the finished search took.
    pub(crate) fn search_elapsed(&self) -> Option<Duration> {
        self.finding.results().and_then(Results::elapsed)
    }

    pub(crate) fn is_search_running(&self) -> bool {
        self.info().is_search_running()
    }

    /// The folder the running search is in, for the text beside the hit count: below the searched folder relative
    /// to it (its own name for the folder itself).
    pub(crate) fn search_location(&self) -> Option<String> {
        self.finding.results()?.location()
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
    pub(in crate::list) fn run_search(&mut self, scope: Scope, query: &str) {
        if self.is_remote() {
            // Searching reads every folder and file below: not over a server connection (the filter works there).
            self.browsing.set_message(filemar_i18n::t("list.search_not_on_server").into(), true);
            return;
        }
        if !self.finding.in_search() {
            // Keep the folder's items in the cache, so leaving the search shows them at once.
            let folder = self.core.folder().to_path_buf();
            self.stash();
            self.core.set_folder(folder);
        }
        // Names below the folder are always searched recursively (this folder alone is filtered instead).
        let recursive = scope != Scope::Contents || self.finding.find().recursive();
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
    pub(in crate::list) fn run_saved(&mut self, saved: SavedSearch) {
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
        self.annotations.colors_mut().clear();
        self.core.content_mut().new_load();
        self.core.viewport_mut().scroll_mut().reset_to = Some(crate::list::geom::V2::ZERO);
        let control = Control::new();
        let (tx, rx) = channel();
        search_worker::spawn(self, root.path().to_path_buf(), job, options, control.clone(), tx);
        self.finding.set_results(Results::new(scope, query, root, saved, rx, control));
    }

    /// Shows the folder again instead of the search results (from the cache, at once); the search box keeps its text.
    pub(crate) fn leave_search(&mut self, cx: &mut Context<Self>) {
        // A saved search's view is its results: the search box only filters them.
        if !self.finding.in_search() || self.in_saved_search() {
            return;
        }
        let find = self.finding.take_find();
        let folder = self.core.folder().to_path_buf();
        self.show_folder(folder, cx);
        self.finding.put_find(find);
        self.rebuild_view();
    }

    /// Stops a running search, keeping the hits found so far.
    pub(crate) fn stop_search(&mut self) {
        if let Some(r) = self.finding.results_mut() {
            r.stop();
        }
    }

    /// Takes the hits found since the last call; returns whether anything changed.
    pub(in crate::list) fn receive_search(&mut self) -> bool {
        let first_new = self.core.listing().len();
        let Some(r) = self.finding.results_mut() else { return false };
        let core = &mut self.core;
        let changed = r.receive(|hits| {
            core.content_mut().listing_mut().append(hits);
            let len = core.listing().len();
            core.sel_mut().resize(len);
        });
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
    pub(in crate::list) fn item_path(&self, i: ItemIx) -> PathBuf {
        self.info().item_path(&self.core, i)
    }

    /// Folder of item `i`.
    pub(in crate::list) fn item_folder(&self, i: ItemIx) -> PathBuf {
        self.info().item_folder(&self.core, i)
    }

    /// Text of the "Folder" column: the searched folder's name plus the relative folder.
    pub(in crate::list) fn result_folder(&self, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(parent) = self.trash_entry(i).and_then(|e| e.original.parent()) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        if let Some(parent) = self.tagged_path(i).and_then(|p| p.as_path().parent()) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        let Some(r) = self.finding.results() else { return };
        let root = r.root().path();
        out.push_str(&root.file_name().map_or_else(|| root.to_string_lossy(), |n| n.to_string_lossy()));
        let dir = r.folder_of(i);
        if !dir.is_empty() {
            out.push(std::path::MAIN_SEPARATOR);
            out.push_str(dir);
        }
    }

    pub(in crate::list) fn result_match(&self, i: ItemIx) -> &str {
        self.finding.results().map_or("", |r| r.match_of(i))
    }
}
