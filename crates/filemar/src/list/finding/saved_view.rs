//! The view of a saved search (`::Search:<id>`): the list shows the search's results, searched again below its
//! folder whenever the view is shown or refreshed. The search box and the quick filters only filter the results
//! there (the box's scope comes back when the tab leaves the view). The results are real files: they can be
//! opened, renamed, deleted, cut, copied and tagged like the hits of any search. A renamed or edited saved search
//! updates the views showing it.

use crate::app_state::settings_store::SettingsStore;
use crate::list::read_error::ReadError;
use crate::list::{Cleared, FileList};
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::search::{self, SavedSearch};
use gpui::Context;

/// The folder `saved` searches below: its own, read from its text once, or `shown` (the folder shown where it was
/// opened) for one without; else why it cannot run (no folder, or one on a server).
fn saved_root(saved: &SavedSearch, shown: Option<&LocalPath>) -> Result<Place, ReadError> {
    // Read as a place again: a hand-edited file may name a server.
    match saved.folder.resolve(shown).and_then(|folder| crate::archive::place_of(folder)) {
        Some(root) if root.is_remote() => Err(ReadError::SearchOnServer),
        Some(root) => Ok(root),
        None => Err(ReadError::SavedSearchNoFolder),
    }
}

impl FileList {
    /// The list shows a saved search's view.
    pub(crate) fn in_saved_search(&self) -> bool {
        matches!(self.core.place(), Some(Place::SavedSearch(_)))
    }

    /// The saved search whose results the list shows, as it was when they were searched.
    pub(crate) fn shown_saved_search(&self) -> Option<&SavedSearch> {
        self.info().shown_saved_search()
    }

    /// The shown results include hidden items (the saved search asks for them).
    pub(in crate::list) fn saved_shows_hidden(&self) -> bool {
        self.shown_saved_search().is_some_and(|s| s.hidden)
    }

    /// The items can be renamed, deleted and cut: a writable folder, or a saved search's results (real files).
    pub(crate) fn items_editable(&self) -> bool {
        self.core.place().is_some_and(Place::items_renamable)
    }

    /// The folder shown where the saved search the list shows was opened (searched by one without a folder of its
    /// own).
    fn search_shown(&self) -> Option<&LocalPath> {
        match self.core.place() {
            Some(Place::SavedSearch(view)) => view.shown.as_ref(),
            _ => None,
        }
    }

    /// Searches the saved search the list's place names (again); a saved search that is gone, or whose folder is
    /// missing or on a server, leaves a note.
    pub(in crate::list) fn open_saved_search(&mut self, cx: &mut Context<Self>) {
        let Some(Place::SavedSearch(view)) = self.core.place() else { return };
        let found = search::saved_by_id(&SettingsStore::read(cx).search.saved_searches, view.id).cloned();
        self.finding.only_filter();
        let shown = self.search_shown().cloned();
        let run =
            found.ok_or(ReadError::SavedSearchGone).and_then(|saved| Ok((saved_root(&saved, shown.as_ref())?, saved)));
        match run {
            Ok((root, saved)) => self.run_saved(saved, root, cx),
            Err(error) => {
                drop(self.finding.take_results());
                self.browsing.fail(error);
                self.clear_items(Cleared::Gone);
            }
        }
        cx.notify();
    }

    /// The saved search shown was renamed or edited (here, in another window or by undo): new criteria search again
    /// (the place stays: it names the search by its id).
    pub(in crate::list) fn sync_saved_search(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown_saved_search() else { return };
        let list = &SettingsStore::read(cx).search.saved_searches;
        // A deleted search's results stay until the view is shown again.
        let Some(now) = search::saved_by_id(list, shown.id).filter(|now| *now != shown) else { return };
        let changed = !now.same_criteria(shown);
        let now = now.clone();
        if changed {
            // A folder that is missing now or on a server: the view says so when it is shown again.
            if let Ok(root) = saved_root(&now, self.search_shown()) {
                self.run_saved(now, root, cx);
            }
        } else if let Some(r) = self.finding.results_mut() {
            r.set_saved(now);
        }
        cx.notify();
    }
}
