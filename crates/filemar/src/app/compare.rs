//! View → Compare the two lists: marks what differs between the tab's list and the second list, recomputed
//! whenever either list shows other items; Edit → Select differences selects what the other side lacks.

use super::{App, Shared};

/// What the marks were computed from: the tab and the shown items of both lists.
pub(super) type CompareKey = (u64, (u64, u64), (u64, u64));

impl App {
    /// Turns comparing on (opening the second list if needed) or off.
    pub(super) fn toggle_compare(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        self.compare.on = !self.compare.on;
        if self.compare.on && self.second.is_none() {
            self.toggle_second_list(ctx, shared);
            self.second_focused = false;
        }
    }

    /// Keeps the marks of both lists up to date (after the frame; cheap unless something changed).
    pub(super) fn compare_after_frame(&mut self, shared: &Shared) {
        let tab_id = self.tabs.active_tab().id;
        let wanted = self.compare.on && self.second.is_some();
        // The marks belong to one tab's list: a tab switch or turning off clears them there.
        if let Some(old) = self.compare.tab.filter(|&id| !wanted || id != tab_id) {
            if let Some(list) = self.tabs.tabs.iter_mut().find(|t| t.id == old).and_then(|t| t.list.as_mut()) {
                list.set_compare(None);
            }
            if let Some(second) = &mut self.second {
                second.list.set_compare(None);
            }
            self.compare.tab = None;
            self.compare.key = None;
        }
        if !wanted {
            self.compare.on &= self.second.is_some();
            return;
        }
        let (Some(a), Some(second)) = (self.tabs.active_tab().list.as_ref(), self.second.as_ref()) else { return };
        let key = (tab_id, a.listing_version(), second.list.listing_version());
        if self.compare.key == Some(key) {
            return;
        }
        let (marks_a, marks_b) =
            filemar_core::compare::compare(a.listing(), second.list.listing(), shared.platform.path_case());
        if let Some(list) = self.tabs.active_list_mut() {
            list.set_compare(Some(marks_a));
        }
        if let Some(second) = &mut self.second {
            second.list.set_compare(Some(marks_b));
        }
        self.compare.key = Some(key);
        self.compare.tab = Some(tab_id);
    }
}

#[derive(Default)]
pub(super) struct CompareState {
    pub on: bool,
    key: Option<CompareKey>,
    /// Tab whose list has marks.
    tab: Option<u64>,
}
