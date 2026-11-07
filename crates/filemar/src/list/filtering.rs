//! The search box state of a list and filtering: in the scope "This folder" the text filters the shown items per
//! keystroke (substring, or wildcards with `*` and `?`); the quick filters (size, date, kind, type) narrow the
//! items further, also search results. Both are applied in [`FileList::rebuild_view`] on the index vector.

use super::FileList;
use super::search::Scope;
use filemar_core::listing::filter::{self, Filter, QuickFilter};
use filemar_core::settings::Settings;

/// Delay after the last keystroke before a search starts (a filter applies at once).
const SEARCH_DELAY: f64 = 0.25;
const CONTENT_SEARCH_DELAY: f64 = 0.45;

#[derive(Default)]
pub struct FindState {
    pub text: String,
    pub scope: Scope,
    pub quick: QuickFilter,
    /// Give the search box the keyboard in the next frame.
    pub focus_request: bool,
    /// Time of the last edit that has not started a search yet.
    pending_since: Option<f64>,
}

impl FindState {
    /// Whether the chips bar is worth showing: a filter, quick filter or search is active.
    pub fn is_active(&self) -> bool {
        !self.text.trim().is_empty() || !self.quick.is_empty()
    }
}

impl FileList {
    pub fn find(&self) -> &FindState {
        &self.find
    }

    /// Focuses the search box with `scope` (Ctrl+F, Ctrl+Shift+F, Ctrl+Shift+I).
    pub fn focus_find(&mut self, scope: Scope, settings: &Settings) {
        self.find.focus_request = true;
        if self.find.scope != scope {
            self.set_find_scope(scope, settings);
        }
    }

    pub fn take_find_focus(&mut self) -> bool {
        std::mem::take(&mut self.find.focus_request)
    }

    pub fn set_find_scope(&mut self, scope: Scope, settings: &Settings) {
        self.find.scope = scope;
        self.find.pending_since = None;
        self.apply_find(settings);
    }

    /// The search box text changed at time `now`.
    pub fn set_find_text(&mut self, text: &str, now: f64, settings: &Settings) {
        if self.find.text == text {
            return;
        }
        self.find.text.clear();
        self.find.text.push_str(text);
        match self.find.scope {
            Scope::Folder => self.rebuild_view(),
            _ if text.trim().is_empty() => self.leave_search(settings),
            _ => {
                self.find.pending_since = Some(now);
                self.ctx.request_repaint_after(std::time::Duration::from_secs_f64(CONTENT_SEARCH_DELAY));
            }
        }
    }

    /// Enter in the search box: search now instead of after the delay.
    pub fn submit_find(&mut self, settings: &Settings) {
        self.find.pending_since = None;
        self.apply_find(settings);
    }

    /// Starts a search whose delay has passed; called every frame.
    pub(super) fn poll_find(&mut self, now: f64, settings: &Settings) {
        let Some(since) = self.find.pending_since else { return };
        let delay = if self.find.scope == Scope::Contents { CONTENT_SEARCH_DELAY } else { SEARCH_DELAY };
        if now - since >= delay {
            self.find.pending_since = None;
            self.apply_find(settings);
        }
    }

    fn apply_find(&mut self, settings: &Settings) {
        match self.find.scope {
            Scope::Folder => {
                self.leave_search(settings);
                self.rebuild_view();
            }
            scope => {
                let text = self.find.text.clone();
                if self.search.as_ref().is_some_and(|r| r.scope == scope && r.query == text && !r.is_running()) {
                    return;
                }
                self.start_search(scope, &text, settings);
            }
        }
    }

    /// Esc in the search box: clears the text and the quick filters, shows the folder again.
    pub fn clear_find(&mut self, settings: &Settings) {
        self.find.text.clear();
        self.find.quick = QuickFilter::default();
        self.find.pending_since = None;
        self.leave_search(settings);
        self.rebuild_view();
    }

    pub fn set_quick(&mut self, quick: QuickFilter) {
        if self.find.quick != quick {
            self.find.quick = quick;
            self.rebuild_view();
        }
    }

    /// The most frequent file types of the shown items, for the "Type" chip.
    pub fn top_extensions(&self) -> Vec<(String, usize)> {
        filter::top_extensions(&self.listing, 12)
    }

    /// Shown items (after hiding and filtering).
    pub fn shown_count(&self) -> usize {
        self.view.len()
    }

    /// Shown names in display order, the cursor item's name and the selected names (self-test).
    pub fn bench_names(&self) -> (Vec<String>, Option<String>, Vec<String>) {
        let name = |i: u32| self.display_name(i as usize).to_owned();
        let shown = self.view.iter().map(|&i| name(i)).collect();
        let selected = self.sel.in_order(&self.view).map(name).collect();
        (shown, self.sel.cursor.map(name), selected)
    }

    /// The status bar message and the load error, if any (self-test).
    pub fn bench_messages(&self) -> (Option<String>, Option<String>) {
        (self.message.as_ref().map(|(m, _)| m.clone()), self.error.clone())
    }

    /// Selects exactly the items named `names`, the first one gets the cursor (self-test).
    pub fn bench_select(&mut self, names: &[&str]) {
        self.sel.clear();
        let hits: Vec<u32> =
            self.view.iter().copied().filter(|&i| names.contains(&self.display_name(i as usize))).collect();
        for &item in hits.iter().rev() {
            self.sel.set(item, true);
            self.sel.cursor = Some(item);
        }
    }

    /// Down arrow in the search box: the list takes over with the first item focused.
    pub fn focus_items(&mut self) {
        if self.sel.cursor.is_none()
            && let Some(&first) = self.view.first()
        {
            self.sel.select_only(first);
            self.scroll_to = Some(first);
        }
        self.keyboard_focus = true;
    }

    /// Items before filtering (for "12 of 340 items").
    pub fn unfiltered_count(&self) -> usize {
        self.order.len()
    }

    pub(super) fn is_filtered(&self) -> bool {
        (self.find.scope == Scope::Folder && !self.find.text.trim().is_empty()) || !self.find.quick.is_empty()
    }

    /// The compiled filter for [`FileList::rebuild_view`]; `None` passes everything.
    pub(super) fn compiled_filter(&self) -> Option<Filter> {
        if !self.is_filtered() {
            return None;
        }
        let text = if self.find.scope == Scope::Folder { self.find.text.as_str() } else { "" };
        let filter = Filter::new(&self.listing, text, &self.find.quick);
        (!filter.is_pass_all()).then_some(filter)
    }

    /// Navigation to another folder resets the filter (the scope stays).
    pub(super) fn reset_find(&mut self) {
        self.find.text.clear();
        self.find.quick = QuickFilter::default();
        self.find.pending_since = None;
    }
}
