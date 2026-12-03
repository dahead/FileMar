//! Filtering and the search box's text: in the scope "This folder" the text filters the shown items per keystroke
//! (substring, or wildcards with `*` and `?`); the quick filters (size, date, kind, type) narrow the items further,
//! also search results. Both are applied in [`FileList::rebuild_view`] on the index vector. In the other scopes the
//! text starts a search after a short pause in typing.

use super::{FindState, Scope};
use crate::app_state::settings_store::SettingsStore;
use crate::list::FileList;
use crate::list::view_states::ViewStates;
use filemar_core::settings::ResultsIn;
use filemar_fs::listing::{self, ExtCount, Filter, QuickFilter};
use gpui::{Context, Task};
use std::time::Duration;

impl FileList {
    pub(crate) fn find(&self) -> &FindState {
        self.finding.find()
    }

    /// Focuses the search box with `scope` (Ctrl+F, Ctrl+Shift+F, Ctrl+Shift+I).
    pub(in crate::list) fn focus_find(&mut self, views: &mut ViewStates, scope: Scope, cx: &mut Context<Self>) {
        self.finding.request_focus();
        if self.finding.find().scope() != scope {
            self.set_find_scope(views, scope, cx);
        }
        cx.notify();
    }

    pub(crate) fn take_find_focus(&mut self) -> bool {
        self.finding.take_focus()
    }

    pub(in crate::list) fn set_find_scope(&mut self, views: &mut ViewStates, scope: Scope, cx: &mut Context<Self>) {
        // A saved search's view only filters its results.
        if self.in_saved_search() && scope != Scope::Folder {
            return;
        }
        self.finding.set_scope(scope);
        self.apply_find(views, cx);
    }

    /// The search box text changed: a filter applies at once, a search starts after a short pause in typing – the
    /// pause returned, whose timer the pane runs ([`Self::wait_for_search`]).
    pub(in crate::list) fn set_find_text(
        &mut self,
        views: &mut ViewStates,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let _span = filemar_ui_base::trace::span("filter");
        if !self.finding.set_text(text) {
            return None;
        }
        let pause = match self.finding.find().scope() {
            // The FSN view's items stay as they are; its search beams follow the text in the next frame.
            Scope::Folder if self.filter_marked() => None,
            Scope::Folder => {
                self.rebuild_view();
                None
            }
            _ if text.trim().is_empty() => {
                self.leave_search(views, cx);
                None
            }
            _ => Some(self.finding.delay()),
        };
        cx.notify();
        pause
    }

    /// The pause after a keystroke started with `timer`, which calls [`Self::poll_find`] when it has passed.
    pub(in crate::list) fn wait_for_search(&mut self, timer: Task<()>) {
        self.finding.wait(timer);
    }

    /// The search box's subfolders button: names are searched in the subfolders or filtered in this folder; a
    /// content search runs again with or without the subfolders.
    pub(in crate::list) fn set_find_recursive(
        &mut self,
        views: &mut ViewStates,
        recursive: bool,
        cx: &mut Context<Self>,
    ) {
        match self.finding.find().scope() {
            Scope::Contents => {
                self.finding.set_recursive(recursive);
                let text = self.finding.find().text().to_owned();
                self.start_search(views, Scope::Contents, &text, cx);
            }
            _ => self.set_find_scope(views, if recursive { Scope::Subfolders } else { Scope::Folder }, cx),
        }
    }

    /// Shows the results of a search started in another tab (setting "Search results in a new tab").
    pub(in crate::list) fn search_here(
        &mut self,
        views: &mut ViewStates,
        scope: Scope,
        recursive: bool,
        query: &str,
        cx: &mut Context<Self>,
    ) {
        self.finding.set_query(scope, recursive, query);
        self.start_search(views, scope, query, cx);
    }

    /// Enter in the search box: search now instead of after the delay.
    pub(in crate::list) fn submit_find(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.finding.stop_waiting();
        self.apply_find(views, cx);
    }

    /// Starts a search whose delay has passed (the timer of [`Self::set_find_text`]).
    pub(in crate::list) fn poll_find(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        if self.finding.due() {
            self.apply_find(views, cx);
        }
    }

    fn apply_find(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        match self.finding.find().scope() {
            Scope::Folder => {
                self.leave_search(views, cx);
                self.rebuild_view();
            }
            scope => {
                let text = self.finding.find().text().to_owned();
                if self.finding.same_search(scope, &text) {
                    return;
                }
                // The first search of a folder can go to a new tab; this tab keeps showing the folder.
                let results_in = SettingsStore::read(cx).search.results_in;
                if results_in == ResultsIn::NewTab && !self.finding.in_search() && !text.trim().is_empty() {
                    let recursive = self.finding.find().recursive();
                    self.finding.set_text("");
                    self.rebuild_view();
                    cx.emit(crate::list::ListEvent::SearchInNewTab { scope, recursive, query: text });
                    cx.notify();
                    return;
                }
                self.start_search(views, scope, &text, cx);
            }
        }
        cx.notify();
    }

    /// Esc in the search box: clears the text and the quick filters, shows the folder again.
    pub(in crate::list) fn clear_find(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.finding.clear();
        self.leave_search(views, cx);
        self.rebuild_view();
        cx.notify();
    }

    pub(crate) fn set_quick(&mut self, quick: QuickFilter, cx: &mut Context<Self>) {
        if self.finding.set_quick(quick) {
            self.rebuild_view();
            cx.notify();
        }
    }

    /// The most frequent file types of the shown items, for the "Type" chip.
    pub(crate) fn top_extensions(&self) -> Vec<ExtCount> {
        listing::top_extensions(self.core.listing(), 12)
    }

    /// Shown items (after hiding and filtering).
    pub(crate) fn shown_count(&self) -> usize {
        self.core.shown().view().len()
    }

    /// Down arrow in the search box: the list takes over with the first item focused.
    pub(crate) fn focus_items(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if self.core.sel().cursor().is_none()
            && let Some(&first) = self.core.shown().view().first()
        {
            self.core.sel_mut().select_only(first);
            self.core.viewport_mut().scroll_mut().to_item = Some(first);
        }
        self.core.viewport_mut().set_keyboard_focus(true);
        window.focus(self.core.focus(), cx);
        cx.notify();
    }

    /// Items before filtering (for "12 of 340 items").
    pub(crate) fn unfiltered_count(&self) -> usize {
        self.core.shown().order().len()
    }

    pub(in crate::list) fn is_filtered(&self) -> bool {
        self.info().is_filtered()
    }

    /// Whether the shown view keeps every item and marks the filter's matches itself (the FSN view's beams).
    pub(in crate::list) fn filter_marked(&self) -> bool {
        crate::app::views::registry().filter_marks(self.core.mode())
    }

    /// The compiled filter for [`FileList::rebuild_view`]; `None` passes everything. The FSN view leaves the
    /// text out.
    pub(in crate::list) fn compiled_filter(&self) -> Option<Filter> {
        if !self.is_filtered() {
            return None;
        }
        let find = self.finding.find();
        let filter = Filter::new(self.core.listing(), self.finding.filter_text(self.filter_marked()), find.quick());
        (!filter.is_pass_all()).then_some(filter)
    }
}
