//! Search results in the list: searching the shown folder's subfolders by name (Ctrl+Shift+F) or by content
//! (Ctrl+Shift+I) replaces the items with the hits ([`Results`]), streamed from a worker. Leaving the search shows the
//! folder again (from the list's cache, at once). A saved search's view shows the same kind of results, searched below
//! the saved search's folder.

use super::search_worker::{self, Job};
use super::{Results, Scope};
use crate::list::read_error::ReadError;
use crate::list::view_states::ViewStates;
use crate::list::{Cleared, FileList};
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::search::{SavedSearch, SearchOptions, Unreadable};
use filemar_ui_base::notice::Notice;
use gpui::Context;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

/// The search whose results the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchState {
    /// No search: the list shows a folder's items (or a saved search's view before its results).
    None,
    Running(SearchKind),
    Done(SearchKind),
}

/// Where a search comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchKind {
    /// Typed into the search box: it can be kept as a saved search.
    Typed,
    /// A saved search, whose view shows the results: it can be edited.
    Saved,
}

impl SearchState {
    pub(crate) fn is_running(self) -> bool {
        matches!(self, SearchState::Running(_))
    }

    /// Where the shown search comes from.
    pub(crate) fn kind(self) -> Option<SearchKind> {
        match self {
            SearchState::None => None,
            SearchState::Running(kind) | SearchState::Done(kind) => Some(kind),
        }
    }
}

impl FileList {
    /// The search whose results the list shows.
    pub(crate) fn search_state(&self) -> SearchState {
        let Some(results) = self.finding.results() else { return SearchState::None };
        let kind = if self.in_saved_search() { SearchKind::Saved } else { SearchKind::Typed };
        if results.is_running() { SearchState::Running(kind) } else { SearchState::Done(kind) }
    }

    pub(crate) fn search_scope(&self) -> Option<Scope> {
        self.finding.results().map(Results::scope)
    }

    /// How long the finished search took.
    pub(crate) fn search_elapsed(&self) -> Option<Duration> {
        self.finding.results().and_then(Results::elapsed)
    }

    /// The folders the finished search could not read.
    pub(crate) fn search_unreadable(&self) -> Unreadable {
        self.finding.results().map(Results::unreadable).unwrap_or_default()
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
    pub(in crate::list) fn start_search(
        &mut self,
        views: &mut ViewStates,
        scope: Scope,
        query: &str,
        cx: &mut Context<Self>,
    ) {
        if scope == Scope::Folder || query.trim().is_empty() {
            self.leave_search(views, cx);
            return;
        }
        self.run_search(scope, query);
        self.watch_folder(cx);
        cx.notify();
    }

    /// Starts a search for a non-empty query (hidden items as shown in the list).
    pub(in crate::list) fn run_search(&mut self, scope: Scope, query: &str) {
        let Some(root) = self.core.place().cloned() else { return };
        if root.is_remote() {
            // Searching reads every folder and file below: not over a server connection (the filter works there).
            self.browsing.set_message(Notice::failure(ReadError::SearchOnServer));
            return;
        }
        if !self.finding.in_search() {
            // Keep the folder's items in the cache, so leaving the search shows them at once.
            self.stash();
            self.core.set_place(Some(root.clone()));
        }
        let recursive = scope.subfolders();
        let options =
            SearchOptions { include_hidden: self.core.shown().show_hidden(), recursive, ..Default::default() };
        let job = match scope {
            Scope::Contents { .. } => Job::Contents(query.to_owned()),
            Scope::Folder | Scope::Names => Job::Names(query.to_owned()),
        };
        self.begin_results(scope, query, root, None, job, options);
    }

    /// Starts the search of the saved search `saved` below its folder `root` (the list shows its view).
    pub(in crate::list) fn run_saved(&mut self, saved: SavedSearch, root: Place) {
        let scope = match saved.content.trim().is_empty() {
            true => Scope::Names,
            false => Scope::Contents { subfolders: saved.subfolders },
        };
        let options = SearchOptions { include_hidden: saved.hidden, recursive: saved.subfolders, ..Default::default() };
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
        // The read stops; the error, the message and the folder colors go.
        self.clear_items(Cleared::Search);
        self.core.content_mut().new_load();
        self.core.viewport_mut().scroll_mut().reset_to = Some(filemar_ui_base::geom::V2::ZERO);
        let control = Control::new();
        let (tx, rx) = channel();
        search_worker::spawn(self, &root, job, options, control.clone(), tx);
        self.finding.set_results(Results::new(scope, query, root, saved, rx, control));
    }

    /// Shows the folder again instead of the search results (from the cache, at once); the search box keeps its text.
    pub(in crate::list) fn leave_search(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        // A saved search's view is its results: the search box only filters them.
        if !self.finding.in_search() || self.in_saved_search() {
            return;
        }
        let Some(place) = self.core.place().cloned() else { return };
        let find = self.finding.take_find();
        self.show_folder(views, place, cx);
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
            let ranks = self.sort_ranks();
            let p = self.core.parts();
            let listing = p.content.listing();
            filemar_fs::listing::sort_indices(listing, &mut new, &ranks, sort.direction, folders);
            filemar_fs::listing::merge_sorted(listing, p.shown.order_mut(), &new, &ranks, sort.direction, folders);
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
}
