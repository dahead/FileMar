//! The view of a saved search (`::Search:<name>`): the list shows the search's results, searched again below its
//! folder whenever the view is shown or refreshed. The search box and the quick filters only filter the results
//! there (the box's scope comes back when the tab leaves the view). The results are real files: they can be
//! opened, renamed, deleted, cut, copied and tagged like the hits of any search. A renamed or edited saved search
//! updates the views showing it.

use super::{FileList, ListEvent, Scope};
use crate::shared::Shared;
use filemar_fs::path::Place;
use filemar_fs::search::{self, SavedSearch};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use gpui::Context;
use std::path::Path;

impl FileList {
    /// The list shows a saved search's view.
    pub(crate) fn in_saved_search(&self) -> bool {
        *self.core.place().kind() == filemar_fs::path::PlaceKind::Search
    }

    /// The saved search whose results the list shows, as it was when they were searched.
    pub(crate) fn shown_saved_search(&self) -> Option<&SavedSearch> {
        self.info().shown_saved_search()
    }

    /// The shown results include hidden items (the saved search asks for them).
    pub(super) fn saved_shows_hidden(&self) -> bool {
        self.shown_saved_search().is_some_and(|s| s.hidden)
    }

    /// The items can be renamed, deleted and cut: a writable folder, or a saved search's results (real files).
    pub(crate) fn items_editable(&self) -> bool {
        self.core.place().kind().items_renamable()
    }

    /// Searches the saved search the list's path names (again); a saved search that is gone leaves a note.
    pub(super) fn open_saved_search(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.core.place().search_name() else { return };
        let found = search::saved_by_name(&Shared::get(cx).settings().saved_searches, name).cloned();
        self.only_filter_find();
        match found {
            Some(saved) if !filemar_fs::server::is_remote(Path::new(&saved.folder)) => self.run_saved(saved),
            other => {
                self.search = None;
                self.loader = None;
                self.take_listing();
                self.reset_names();
                self.core.shown_mut().order_mut().clear();
                self.core.shown_mut().view_mut().clear();
                self.core.sel_mut().reset(0);
                let note =
                    if other.is_some() { tr_mark!("list.search_not_on_server") } else { tr_mark!("saved_search.gone") };
                self.error = Some(t(note).to_owned());
            }
        }
        cx.notify();
    }

    /// The search box only filters in a saved search's view: its scope is put aside until the view is left.
    fn only_filter_find(&mut self) {
        if self.saved_scope.is_none() {
            self.saved_scope = Some((self.find.scope, self.find.recursive));
        }
        self.find.scope = Scope::Folder;
        self.find.recursive = false;
        self.find_timer = None;
    }

    /// Leaving a saved search's view: the search box's scope from before comes back.
    pub(super) fn restore_find_scope(&mut self) {
        if let Some((scope, recursive)) = self.saved_scope.take() {
            self.find.scope = scope;
            self.find.recursive = recursive;
        }
    }

    /// The saved search shown was renamed or edited (here, in another window or by undo): the view follows its new
    /// name, and new criteria search again.
    pub(super) fn sync_saved_search(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown_saved_search() else { return };
        let list = &Shared::get(cx).settings().saved_searches;
        // A deleted search's results stay until the view is shown again.
        let Some(now) = search::saved_by_id(list, &shown.id).filter(|now| *now != shown) else { return };
        let (renamed, changed) = (now.name != shown.name, !now.same_criteria(shown));
        let now = now.clone();
        if renamed {
            self.core.set_folder(Place::saved_search(&now.name).into_path());
            cx.emit(ListEvent::Shown(self.core.folder().to_path_buf()));
        }
        if changed {
            self.run_saved(now);
        } else if let Some(r) = &mut self.search {
            r.saved = Some(Box::new(now));
        }
        cx.notify();
    }
}
