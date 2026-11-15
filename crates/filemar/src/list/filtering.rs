//! The search box state of a list and filtering: in the scope "This folder" the text filters the shown items per
//! keystroke (substring, or wildcards with `*` and `?`); the quick filters (size, date, kind, type) narrow the
//! items further, also search results. Both are applied in [`FileList::rebuild_view`] on the index vector.

use super::FileList;
use super::search::Scope;
use filemar_core::listing::filter::{self, Filter, QuickFilter};
use gpui::Context;
use std::time::{Duration, Instant};

/// Delay after the last keystroke before a search starts (a filter applies at once).
const SEARCH_DELAY: Duration = Duration::from_millis(250);
const CONTENT_SEARCH_DELAY: Duration = Duration::from_millis(450);

#[derive(Default)]
pub struct FindState {
    pub text: String,
    pub scope: Scope,
    /// Subfolders are searched too (the box's subfolders button): names are searched below the folder instead of
    /// filtering it, file contents in the subfolders as well.
    pub recursive: bool,
    pub quick: QuickFilter,
    /// Give the search box the keyboard in the next frame.
    pub focus_request: bool,
    /// Time of the last edit that has not started a search yet.
    pending_since: Option<Instant>,
}

impl FindState {
    /// Empty, searching the subfolders too or only this folder as the settings say.
    pub fn new(settings: &filemar_core::settings::Settings) -> Self {
        let recursive = settings.search_recursive;
        let scope = if recursive { Scope::Subfolders } else { Scope::Folder };
        FindState { scope, recursive, ..Default::default() }
    }

    /// Whether the filter with its chips stays open: a filter, quick filter or search is active.
    pub fn is_active(&self) -> bool {
        !self.text.trim().is_empty() || !self.quick.is_empty()
    }
}

impl FileList {
    pub fn find(&self) -> &FindState {
        &self.find
    }

    /// Focuses the search box with `scope` (Ctrl+F, Ctrl+Shift+F, Ctrl+Shift+I).
    pub fn focus_find(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.find.focus_request = true;
        if self.find.scope != scope {
            self.set_find_scope(scope, cx);
        }
        cx.notify();
    }

    pub fn take_find_focus(&mut self) -> bool {
        std::mem::take(&mut self.find.focus_request)
    }

    pub fn set_find_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.find.scope = scope;
        match scope {
            Scope::Folder => self.find.recursive = false,
            Scope::Subfolders => self.find.recursive = true,
            Scope::Contents => {}
        }
        self.find.pending_since = None;
        self.find_timer = None;
        self.apply_find(cx);
    }

    /// The search box text changed: a filter applies at once, a search starts after a short pause in typing.
    pub fn set_find_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.find.text == text {
            return;
        }
        self.find.text.clear();
        self.find.text.push_str(text);
        match self.find.scope {
            Scope::Folder => self.rebuild_view(),
            _ if text.trim().is_empty() => self.leave_search(cx),
            scope => {
                self.find.pending_since = Some(Instant::now());
                let delay = if scope == Scope::Contents { CONTENT_SEARCH_DELAY } else { SEARCH_DELAY };
                self.find_timer = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    let _ = this.update(cx, |list, cx| list.poll_find(cx));
                }));
            }
        }
        cx.notify();
    }

    /// The search box's subfolders button: names are searched in the subfolders or filtered in this folder; a
    /// content search runs again with or without the subfolders.
    pub fn set_find_recursive(&mut self, recursive: bool, cx: &mut Context<Self>) {
        match self.find.scope {
            Scope::Contents => {
                self.find.recursive = recursive;
                let text = self.find.text.clone();
                self.start_search(Scope::Contents, &text, cx);
            }
            _ => self.set_find_scope(if recursive { Scope::Subfolders } else { Scope::Folder }, cx),
        }
    }

    /// Shows the results of a search started in another tab (setting "Search results in a new tab").
    pub fn search_here(&mut self, scope: Scope, recursive: bool, query: &str, cx: &mut Context<Self>) {
        self.find.text = query.to_owned();
        self.find.scope = scope;
        self.find.recursive = recursive;
        self.start_search(scope, query, cx);
    }

    /// Enter in the search box: search now instead of after the delay.
    pub fn submit_find(&mut self, cx: &mut Context<Self>) {
        self.find.pending_since = None;
        self.find_timer = None;
        self.apply_find(cx);
    }

    /// Starts a search whose delay has passed (the timer of [`Self::set_find_text`]).
    fn poll_find(&mut self, cx: &mut Context<Self>) {
        let Some(since) = self.find.pending_since else { return };
        let delay = if self.find.scope == Scope::Contents { CONTENT_SEARCH_DELAY } else { SEARCH_DELAY };
        if since.elapsed() >= delay {
            self.find.pending_since = None;
            self.apply_find(cx);
        }
    }

    fn apply_find(&mut self, cx: &mut Context<Self>) {
        match self.find.scope {
            Scope::Folder => {
                self.leave_search(cx);
                self.rebuild_view();
            }
            scope => {
                let text = self.find.text.clone();
                if self.search.as_ref().is_some_and(|r| r.scope == scope && r.query == text && !r.is_running()) {
                    return;
                }
                // The first search of a folder can go to a new tab; this tab keeps showing the folder.
                let new_tab = crate::shared::Shared::get(cx).settings.search_new_tab;
                if new_tab && self.search.is_none() && !text.trim().is_empty() {
                    let recursive = self.find.recursive;
                    self.find.text.clear();
                    self.rebuild_view();
                    cx.emit(super::ListEvent::SearchInNewTab { scope, recursive, query: text });
                    cx.notify();
                    return;
                }
                self.start_search(scope, &text, cx);
            }
        }
        cx.notify();
    }

    /// Esc in the search box: clears the text and the quick filters, shows the folder again.
    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        self.find.text.clear();
        self.find.quick = QuickFilter::default();
        self.find.pending_since = None;
        self.find_timer = None;
        self.leave_search(cx);
        self.rebuild_view();
        cx.notify();
    }

    pub fn set_quick(&mut self, quick: QuickFilter, cx: &mut Context<Self>) {
        if self.find.quick != quick {
            self.find.quick = quick;
            self.rebuild_view();
            cx.notify();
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
    pub fn focus_items(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if self.sel.cursor.is_none()
            && let Some(&first) = self.view.first()
        {
            self.sel.select_only(first);
            self.scroll.to_item = Some(first);
        }
        self.keyboard_focus = true;
        window.focus(&self.focus, cx);
        cx.notify();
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
