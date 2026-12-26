//! Search results in the list: searching the shown folder's subfolders by name (Ctrl+Shift+F) or by content
//! (Ctrl+Shift+I) replaces the items with the hits ([`Results`]), streamed from a job of the operations panel that
//! the window starts ([`ListEvent::SearchStarted`]). Leaving the search shows the
//! folder again (from the list's cache, at once). A saved search's view shows the same kind of results, searched below
//! the saved search's folder. A typed search is a step of the tab's history: entering and leaving it are recorded
//! there, and Back or Forward to it shows the hits the list kept when it left them, or searches again
//! ([`FileList::show_search`]).

use super::search_worker::{self, Job};
use super::{LeftSearch, Results, Scope};
use crate::list::read_error::ReadError;
use crate::list::view_states::ViewStates;
use crate::list::{Cleared, FileList, ListEvent};
use crate::ops::SearchJob;
use filemar_core::navigation::{Heading, HistoryStep, SearchStep};
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::search::{ContentQuery, SavedSearch, SearchOptions};
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::notice::Notice;
use gpui::Context;
use std::path::PathBuf;
use std::sync::mpsc::channel;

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

    pub(crate) fn is_search_running(&self) -> bool {
        self.info().is_search_running()
    }

    /// "Searching subfolders … 120 results · src", "461 results in 9.6 s · 1 folder could not be read": how far the
    /// shown search is, for the status bar.
    pub(crate) fn search_status(&self) -> Option<String> {
        use filemar_ui_base::format::{decimal, thousands};
        let results = self.finding.results()?;
        let mut out = String::new();
        if results.is_running() {
            out.push_str(t(if results.scope().is_contents() {
                tr_mark!("find.searching_file_contents")
            } else {
                tr_mark!("find.searching")
            }));
        }
        // The hits as found, before the filter and the quick filters narrow them.
        let found = self.core.shown().order().len();
        let mut number = String::new();
        thousands(found as u64, &mut number);
        out.push_str(&filemar_i18n::tn!("find.results", found, number));
        // Where the running search is, so it is plain that it goes on.
        if let Some(location) = results.location() {
            out.push_str(" · ");
            out.push_str(&location);
        }
        if let Some(elapsed) = results.elapsed() {
            let mut secs = String::new();
            decimal(elapsed.as_secs_f64(), 1, &mut secs);
            out.push_str(&filemar_i18n::tf!("find.in_seconds", secs));
        }
        // Folders left out: the hits may be incomplete.
        let unreadable = results.unreadable().folders;
        if unreadable > 0 {
            number.clear();
            thousands(unreadable, &mut number);
            out.push_str(" · ");
            out.push_str(&filemar_i18n::tn!("find.unreadable_folders", unreadable, number));
        }
        Some(out)
    }

    /// The step of the tab's history the list is on: the typed search whose results it shows, else its place.
    pub(crate) fn history_step(&self) -> Option<HistoryStep> {
        match self.search_step() {
            Some(search) => Some(HistoryStep::Search(search)),
            None => self.core.place().cloned().map(HistoryStep::Place),
        }
    }

    /// The typed search whose results the list shows, as the history names it (none in a saved search's view).
    fn search_step(&self) -> Option<SearchStep> {
        if self.in_saved_search() {
            return None;
        }
        let results = self.finding.results()?;
        let scope = results.scope().search()?;
        Some(SearchStep { folder: results.root().clone(), scope, query: results.query().to_owned() })
    }

    /// The list leaves the search results it shows: a finished typed search is kept with its hits, selection and
    /// scroll position for Back and Forward ([`LeftSearch`]); a running one stops with the rest of the results.
    pub(in crate::list) fn keep_left_search(&mut self) {
        let Some(step) = self.search_step() else { return };
        if self.finding.results().is_none_or(Results::is_running) {
            return;
        }
        let Some(results) = self.finding.take_results() else { return };
        let left = LeftSearch {
            step,
            results,
            items: self.take_items(),
            annotations: self.annotations.stash(),
            sort: self.core.shown().sort(),
            folders: self.core.shown().folders(),
            scroll: self.core.viewport().scroll().offset,
        };
        self.finding.keep_left(left);
    }

    /// Shows the search `step` of the tab's history without recording it: the hits the list kept when it left this
    /// search, with their selection and scroll position; else the search runs again below its folder.
    pub(in crate::list) fn show_search(&mut self, views: &mut ViewStates, step: SearchStep, cx: &mut Context<Self>) {
        let scope = Scope::of_search(step.scope);
        let case = filemar_platform::current().path_case();
        let Some(left) = self.finding.take_left(&step, case) else {
            self.show_folder(views, step.folder, cx);
            self.finding.set_query(scope, &step.query);
            self.search_or_leave(views, scope, &step.query, cx);
            return;
        };
        self.leave_shown(views, &step.folder, cx);
        self.core.set_place(Some(step.folder.clone()));
        self.load_look(views, cx);
        self.core.restore_items(left.items);
        // Before the view is built: it groups by tag and needs the real paths.
        self.annotations.restore(left.annotations);
        self.finding.set_results(left.results);
        self.finding.set_query(scope, &step.query);
        self.core.viewport_mut().scroll_mut().reset_to = Some(left.scroll);
        if left.sort != self.core.shown().sort() || left.folders != self.core.shown().folders() {
            self.resort();
        } else {
            self.rebuild_view();
        }
        self.core.new_load();
        self.watch_folder(cx);
        cx.emit(ListEvent::Shown(step.folder));
        cx.notify();
    }

    /// Starts (or restarts) a search below the shown folder; an empty query leaves the search. Entering a search
    /// from the folder is a step of the tab's history ([`ListEvent::Navigated`]); a new text for the search shown
    /// is not.
    pub(in crate::list) fn start_search(
        &mut self,
        views: &mut ViewStates,
        scope: Scope,
        query: &str,
        cx: &mut Context<Self>,
    ) {
        let from = if self.finding.in_search() { None } else { self.core.place().cloned() };
        self.search_or_leave(views, scope, query, cx);
        if let (Some(from), Some(to)) = (from, self.search_step()) {
            self.turn_page(Heading::Deeper, cx);
            cx.emit(ListEvent::Navigated { from: HistoryStep::Place(from), to: HistoryStep::Search(to) });
        }
    }

    /// [`Self::start_search`] without recording anything in the history.
    fn search_or_leave(&mut self, views: &mut ViewStates, scope: Scope, query: &str, cx: &mut Context<Self>) {
        if scope == Scope::Folder || query.trim().is_empty() {
            self.leave_search(views, cx);
            return;
        }
        self.run_search(scope, query, cx);
        self.watch_folder(cx);
        cx.notify();
    }

    /// Starts a search for a non-empty query (hidden items as shown in the list).
    pub(in crate::list) fn run_search(&mut self, scope: Scope, query: &str, cx: &mut Context<Self>) {
        let Some(root) = self.core.place().cloned() else { return };
        if root.is_remote() {
            // Searching reads every folder and file below: not over a server connection (the filter works there).
            self.browsing.set_message(Notice::failure(ReadError::SearchOnServer));
            return;
        }
        // A content search without a text to search (`""`) does not start.
        let job = match scope {
            Scope::Contents { .. } => match ContentQuery::new(query) {
                Some(contents) => Job::Contents(contents),
                None => return,
            },
            Scope::Folder | Scope::Names => Job::Names(query.to_owned()),
        };
        if !self.finding.in_search() {
            // Keep the folder's items in the cache, so leaving the search shows them at once.
            self.stash();
            self.core.set_place(Some(root.clone()));
        }
        let recursive = scope.subfolders();
        let options =
            SearchOptions { include_hidden: self.core.shown().show_hidden(), recursive, ..Default::default() };
        self.begin_results(scope, query, root, None, job, options, cx);
    }

    /// Starts the search of the saved search `saved` below its folder `root` (the list shows its view).
    pub(in crate::list) fn run_saved(&mut self, saved: SavedSearch, root: Place, cx: &mut Context<Self>) {
        let scope = match saved.content {
            None => Scope::Names,
            Some(_) => Scope::Contents { subfolders: saved.subfolders },
        };
        let options = SearchOptions { include_hidden: saved.hidden, recursive: saved.subfolders, ..Default::default() };
        let saved = Box::new(saved);
        let job = Job::Saved(saved.clone());
        self.begin_results(scope, "", root, Some(saved), job, options, cx);
    }

    /// Empties the list and asks the window to start `job` below `root` as a job of the operations panel; the hits
    /// stream in ([`Self::receive_search`]).
    #[expect(clippy::too_many_arguments, reason = "the search's parts as its two callers have them")]
    fn begin_results(
        &mut self,
        scope: Scope,
        query: &str,
        root: Place,
        saved: Option<Box<SavedSearch>>,
        job: Job,
        options: SearchOptions,
        cx: &mut Context<Self>,
    ) {
        // The read stops; the error, the message and the folder colors go.
        self.clear_items(Cleared::Search);
        self.core.new_load();
        self.core.viewport_mut().scroll_mut().reset_to = Some(filemar_ui_base::geom::V2::ZERO);
        let control = Control::new();
        let (tx, rx) = channel();
        let what = match &saved {
            Some(saved) => saved.name.clone(),
            None => query.to_owned(),
        };
        let run = search_worker::work(self, &root, job, options, tx);
        let search = SearchJob { root: root.to_path(), what, control: control.clone(), run };
        self.finding.set_results(Results::new(scope, query, root, saved, rx, control));
        cx.emit(ListEvent::SearchStarted(search));
    }

    /// Shows the folder again instead of the search results (from the cache, at once); the search box keeps its text.
    /// The tab's history hears of it ([`ListEvent::SearchLeft`]), and a finished search keeps its hits for Forward.
    pub(in crate::list) fn leave_search(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        // A saved search's view is its results: the search box only filters them.
        if !self.finding.in_search() || self.in_saved_search() {
            return;
        }
        let Some(place) = self.core.place().cloned() else { return };
        let step = self.search_step();
        let find = self.finding.take_find();
        self.show_folder(views, place, cx);
        self.finding.put_find(find);
        self.rebuild_view();
        if let Some(step) = step {
            self.turn_page(Heading::Back, cx);
            cx.emit(ListEvent::SearchLeft(step));
        }
    }

    /// Takes the hits found since the last call; returns whether anything changed.
    pub(in crate::list) fn receive_search(&mut self) -> bool {
        let Some(r) = self.finding.results_mut() else { return false };
        let core = &mut self.core;
        let mut new: Vec<ItemIx> = Vec::new();
        let changed = r.receive(|hits| new.extend(core.append_items(hits)));
        if !new.is_empty() {
            // The new hits are sorted on their own and merged in: sorting all hits again for every batch made a
            // long search quadratic on the UI thread.
            let (sort, folders) = (self.core.shown().sort(), self.core.shown().folders());
            let ranks = self.sort_ranks();
            self.core.change_order(|listing, order| {
                filemar_fs::listing::sort_indices(listing, &mut new, &ranks, sort.direction, folders);
                filemar_fs::listing::merge_sorted(listing, order, &new, &ranks, sort.direction, folders);
            });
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
