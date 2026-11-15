//! View → Compare the two lists: marks what differs between the tab's list and the second list, recomputed
//! whenever either list shows other items; Edit → Select differences selects what the other side lacks.

use super::Root;
use crate::shared::Shared;
use gpui::{Context, Window};

/// What the marks were computed from: the tab and the shown items of both lists.
type CompareKey = (u64, (u64, u64), (u64, u64));

#[derive(Default)]
pub(super) struct CompareState {
    pub on: bool,
    key: Option<CompareKey>,
    /// Tab whose list has marks.
    tab: Option<u64>,
}

impl Root {
    /// Turns comparing on (opening the second list if needed) or off.
    pub(super) fn toggle_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compare.on = !self.compare.on;
        if self.compare.on && self.second.is_none() {
            self.toggle_second_list(window, cx);
            self.second_focused = false;
            self.focus_list(window, cx);
        }
        cx.notify();
    }

    /// Keeps the marks of both lists up to date (before drawing; cheap unless something changed).
    pub(super) fn sync_compare(&mut self, cx: &mut Context<Self>) {
        let tab_id = self.tabs.active_tab().id;
        let wanted = self.compare.on && self.second.is_some();
        // The marks belong to one tab's list: a tab switch or turning off clears them there.
        if let Some(old) = self.compare.tab.filter(|&id| !wanted || id != tab_id) {
            if let Some(list) = self.tabs.tabs.iter().find(|t| t.id == old).and_then(|t| t.list.clone()) {
                list.update(cx, |l, cx| l.set_compare(None, cx));
            }
            if let Some(second) = &self.second {
                second.list.update(cx, |l, cx| l.set_compare(None, cx));
            }
            self.compare.tab = None;
            self.compare.key = None;
        }
        if !wanted {
            self.compare.on &= self.second.is_some();
            return;
        }
        let (Some(a), Some(second)) = (self.tabs.active_list().cloned(), self.second.as_ref()) else { return };
        let b = second.list.clone();
        // A folder still streaming in would be compared again for every batch: wait until both are read. Marks of
        // the items before stay off meanwhile (they are indexed by the old listing).
        if a.read(cx).is_loading() || b.read(cx).is_loading() {
            if self.compare.key.take().is_some() {
                a.update(cx, |l, cx| l.set_compare(None, cx));
                b.update(cx, |l, cx| l.set_compare(None, cx));
            }
            return;
        }
        let key = (tab_id, a.read(cx).listing_version(), b.read(cx).listing_version());
        if self.compare.key == Some(key) {
            return;
        }
        let case = Shared::get(cx).platform.path_case();
        let (marks_a, marks_b) = filemar_core::compare::compare(a.read(cx).listing(), b.read(cx).listing(), case);
        a.update(cx, |l, cx| l.set_compare(Some(marks_a), cx));
        b.update(cx, |l, cx| l.set_compare(Some(marks_b), cx));
        self.compare.key = Some(key);
        self.compare.tab = Some(tab_id);
    }
}
