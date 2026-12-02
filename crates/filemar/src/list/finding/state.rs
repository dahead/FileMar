//! The state of the search box (text, scope, subfolders, quick filters, the delay before a search starts), the
//! search results shown instead of the folder's items, and the box's scope put aside while a saved search's view
//! is shown.

use super::{Results, Scope};
use crate::list::Lifecycle;
use filemar_core::settings::ModeId;
use filemar_fs::listing::QuickFilter;
use filemar_view::view_cx::KeptFolders;
use gpui::Task;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Delay after the last keystroke before a search starts (a filter applies at once).
const SEARCH_DELAY: Duration = Duration::from_millis(250);
const CONTENT_SEARCH_DELAY: Duration = Duration::from_millis(450);

/// What the search box holds.
#[derive(Default)]
pub(crate) struct FindState {
    text: String,
    scope: Scope,
    /// Subfolders are searched too (the box's subfolders button): names are searched below the folder instead of
    /// filtering it, file contents in the subfolders as well.
    recursive: bool,
    quick: QuickFilter,
    /// Give the search box the keyboard in the next frame.
    focus_request: bool,
    /// Time of the last edit that has not started a search yet.
    pending_since: Option<Instant>,
}

impl FindState {
    /// Empty, searching the subfolders too or only this folder as the settings say.
    fn new(settings: &filemar_core::settings::Settings) -> Self {
        let recursive = settings.search_recursive;
        let scope = if recursive { Scope::Subfolders } else { Scope::Folder };
        FindState { scope, recursive, ..Default::default() }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn scope(&self) -> Scope {
        self.scope
    }

    /// The subfolders button is on.
    pub(crate) fn recursive(&self) -> bool {
        self.recursive
    }

    pub(crate) fn quick(&self) -> &QuickFilter {
        &self.quick
    }

    /// Whether the filter with its chips stays open: a filter, quick filter or search is active.
    pub(crate) fn is_active(&self) -> bool {
        !self.text.trim().is_empty() || !self.quick.is_empty()
    }

    /// What the bars show of the box, for the list's chrome stamp.
    fn stamp(&self) -> (&str, Scope, &QuickFilter, bool) {
        (&self.text, self.scope, &self.quick, self.focus_request)
    }
}

/// The search box, its delay and what it found.
pub(in crate::list) struct Finding {
    find: FindState,
    /// Starts the search when the delay after the last keystroke has passed.
    timer: Option<Task<()>>,
    /// Search results shown instead of the folder's items.
    results: Option<Results>,
    /// The search box's scope and subfolders button from before a saved search's view, which only filters (they
    /// come back when the tab leaves the view).
    saved_scope: Option<(Scope, bool)>,
    /// What the shown view keeps among the shown items while the list filters (the landscape's subfolders with
    /// matches below them), as the view handed it over.
    kept: Option<KeptFolders>,
}

impl Finding {
    pub(in crate::list) fn new(settings: &filemar_core::settings::Settings) -> Self {
        Finding { find: FindState::new(settings), timer: None, results: None, saved_scope: None, kept: None }
    }

    pub(in crate::list) fn find(&self) -> &FindState {
        &self.find
    }

    /// What the view of `kept.mode` keeps while the list filters, from now on.
    pub(in crate::list) fn set_kept(&mut self, kept: Option<KeptFolders>) {
        self.kept = kept;
    }

    /// The names of the subfolders kept among the shown items while the filter's text applies in `mode` (a quick
    /// filter keeps none).
    pub(in crate::list) fn kept_while_filtering(&self, mode: ModeId) -> HashSet<String> {
        let find = &self.find;
        match &self.kept {
            Some(k) if k.mode == mode && find.scope() == Scope::Folder && find.quick().is_empty() => {
                k.keep.kept(find.text())
            }
            _ => HashSet::new(),
        }
    }

    /// Gives the search box the keyboard in the next frame.
    pub(in crate::list) fn request_focus(&mut self) {
        self.find.focus_request = true;
    }

    pub(in crate::list) fn take_focus(&mut self) -> bool {
        std::mem::take(&mut self.find.focus_request)
    }

    /// Sets the scope; the subfolders button follows it (a content search keeps it), and a pending search stops
    /// waiting.
    pub(in crate::list) fn set_scope(&mut self, scope: Scope) {
        self.find.scope = scope;
        match scope {
            Scope::Folder => self.find.recursive = false,
            Scope::Subfolders => self.find.recursive = true,
            Scope::Contents => {}
        }
        self.stop_waiting();
    }

    /// Sets the box's text; answers whether it changed.
    pub(in crate::list) fn set_text(&mut self, text: &str) -> bool {
        if self.find.text == text {
            return false;
        }
        self.find.text.clear();
        self.find.text.push_str(text);
        true
    }

    /// The box of a search started in another tab (setting "Search results in a new tab").
    pub(in crate::list) fn set_query(&mut self, scope: Scope, recursive: bool, query: &str) {
        query.clone_into(&mut self.find.text);
        self.find.scope = scope;
        self.find.recursive = recursive;
    }

    pub(in crate::list) fn set_recursive(&mut self, recursive: bool) {
        self.find.recursive = recursive;
    }

    /// Sets the quick filters; answers whether they changed.
    pub(in crate::list) fn set_quick(&mut self, quick: QuickFilter) -> bool {
        if self.find.quick == quick {
            return false;
        }
        self.find.quick = quick;
        true
    }

    /// Esc in the search box: no text, no quick filters, no search waiting.
    pub(in crate::list) fn clear(&mut self) {
        self.find.text.clear();
        self.find.quick = QuickFilter::default();
        self.stop_waiting();
    }

    /// Another folder is shown: search results are not cached (dropping them stops their search), a saved search's
    /// scope comes back, the filter goes.
    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft => {
                drop(self.results.take());
                self.restore_scope();
                self.reset();
            }
            Lifecycle::ItemsCleared(_) | Lifecycle::Unloaded => {}
        }
    }

    /// Navigation to another folder resets the filter (the scope stays).
    pub(in crate::list) fn reset(&mut self) {
        self.find.text.clear();
        self.find.quick = QuickFilter::default();
        self.find.pending_since = None;
    }

    /// Takes the box, so it survives showing the folder again ([`Self::put_find`]).
    pub(in crate::list) fn take_find(&mut self) -> FindState {
        std::mem::take(&mut self.find)
    }

    pub(in crate::list) fn put_find(&mut self, find: FindState) {
        self.find = find;
    }

    /// The text the compiled filter takes: the box's text while it filters this folder, except in the FSN view,
    /// which keeps every item in its place and fades what does not match instead.
    pub(in crate::list) fn filter_text(&self, fsn: bool) -> &str {
        if self.find.scope == Scope::Folder && !fsn { self.find.text.as_str() } else { "" }
    }

    /// How long a search waits after the last keystroke in the box's scope.
    pub(in crate::list) fn delay(&self) -> Duration {
        if self.find.scope == Scope::Contents { CONTENT_SEARCH_DELAY } else { SEARCH_DELAY }
    }

    /// The delay starts now; `timer` asks [`Self::due`] when it has passed.
    pub(in crate::list) fn wait(&mut self, timer: Task<()>) {
        self.find.pending_since = Some(Instant::now());
        self.timer = Some(timer);
    }

    /// Whether the delay of a waiting search has passed; the waiting ends then.
    pub(in crate::list) fn due(&mut self) -> bool {
        let Some(since) = self.find.pending_since else { return false };
        if since.elapsed() >= self.delay() {
            self.find.pending_since = None;
            return true;
        }
        false
    }

    /// No search waits any longer (Enter searches now, the scope changed, Esc).
    pub(in crate::list) fn stop_waiting(&mut self) {
        self.find.pending_since = None;
        self.timer = None;
    }

    /// The box only filters in a saved search's view: its scope is put aside until the view is left.
    pub(in crate::list) fn only_filter(&mut self) {
        if self.saved_scope.is_none() {
            self.saved_scope = Some((self.find.scope, self.find.recursive));
        }
        self.find.scope = Scope::Folder;
        self.find.recursive = false;
        self.timer = None;
    }

    /// Leaving a saved search's view: the box's scope from before comes back.
    fn restore_scope(&mut self) {
        if let Some((scope, recursive)) = self.saved_scope.take() {
            self.find.scope = scope;
            self.find.recursive = recursive;
        }
    }

    pub(in crate::list) fn results(&self) -> Option<&Results> {
        self.results.as_ref()
    }

    pub(in crate::list) fn results_mut(&mut self) -> Option<&mut Results> {
        self.results.as_mut()
    }

    /// Search results are shown instead of the folder's items.
    pub(in crate::list) fn in_search(&self) -> bool {
        self.results.is_some()
    }

    /// The items may not be unloaded: search hits cannot be read again.
    pub(in crate::list) fn pins_items(&self) -> bool {
        self.in_search()
    }

    /// What the window's bars read of it: the search box and the results.
    pub(in crate::list) fn stamp(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash as _;
        self.find.stamp().hash(h);
        self.results.as_ref().map(Results::stamp).hash(h);
    }

    /// Shows `results`; results shown before are dropped, which stops their search.
    pub(in crate::list) fn set_results(&mut self, results: Results) {
        self.results = Some(results);
    }

    pub(in crate::list) fn take_results(&mut self) -> Option<Results> {
        self.results.take()
    }

    /// The shown results are the finished search for `query` in `scope` (searching it again would change nothing).
    pub(in crate::list) fn same_search(&self, scope: Scope, query: &str) -> bool {
        self.results.as_ref().is_some_and(|r| r.scope() == scope && r.query() == query && !r.is_running())
    }
}

#[cfg(test)]
mod tests {
    use super::{Finding, Scope};
    use crate::list::Lifecycle;

    #[test]
    fn leaving_the_folder_restores_the_scope_and_clears_the_filter() {
        let mut f = Finding::new(&filemar_core::settings::Settings::default());
        f.find.scope = Scope::Contents;
        f.find.recursive = true;
        f.only_filter();
        f.find.text = "abc".into();
        f.on_lifecycle(Lifecycle::FolderLeft);
        assert_eq!(f.find.scope, Scope::Contents);
        assert!(f.find.recursive);
        assert!(f.find.text.is_empty());
        assert!(!f.in_search());
    }
}
