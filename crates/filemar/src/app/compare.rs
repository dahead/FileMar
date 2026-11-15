//! View → Compare the two lists: marks what differs between the tab's list and the second list, compared again on
//! a worker whenever either list's items change (sorting and filtering do not count); Edit → Select differences
//! selects what the other side lacks. The marks shown stay until new ones are ready, so nothing flickers.

use super::Root;
use crate::list::ListingStamp;
use crate::shared::Shared;
use gpui::{Context, Task, Window};

/// What marks are computed from: the tab and the items of both lists.
type CompareKey = (u64, ListingStamp, ListingStamp);

#[derive(Default)]
pub(super) struct CompareState {
    pub on: bool,
    /// What the marks on screen were computed from.
    done: Option<CompareKey>,
    /// The comparison running on a worker (one at a time; a newer state is compared once it is done).
    running: Option<(CompareKey, Task<()>)>,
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

    /// Keeps the marks of both lists up to date (before drawing; constant time unless a comparison starts).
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
            self.compare.done = None;
            self.compare.running = None;
        }
        if !wanted {
            self.compare.on &= self.second.is_some();
            return;
        }
        let (Some(a), Some(second)) = (self.tabs.active_list().cloned(), self.second.as_ref()) else { return };
        let b = second.list.clone();
        self.compare.tab = Some(tab_id);
        // A folder still streaming in would be compared again for every batch: wait until both are read.
        if self.compare.running.is_some() || a.read(cx).is_loading() || b.read(cx).is_loading() {
            return;
        }
        let key = (tab_id, a.read(cx).listing_stamp(), b.read(cx).listing_stamp());
        if self.compare.done == Some(key) {
            return;
        }
        let (listing_a, _) = a.read(cx).listing_handle();
        let (listing_b, _) = b.read(cx).listing_handle();
        let case = Shared::get(cx).platform.path_case();
        let work =
            cx.background_executor().spawn(async move { filemar_core::compare::compare(&listing_a, &listing_b, case) });
        let task = cx.spawn(async move |root, cx| {
            let marks = work.await;
            let _ = root.update(cx, |root, cx| root.compare_done(key, marks, cx));
        });
        self.compare.running = Some((key, task));
    }

    /// A comparison is done: its marks go to every list whose item indices still mean the same items (they may be
    /// a little out of date; `sync_compare` compares again then).
    fn compare_done(
        &mut self,
        key: CompareKey,
        (marks_a, marks_b): (Vec<filemar_core::compare::CompareMark>, Vec<filemar_core::compare::CompareMark>),
        cx: &mut Context<Self>,
    ) {
        if self.compare.running.as_ref().map(|(k, _)| *k) != Some(key) {
            return;
        }
        self.compare.running = None;
        let (tab_id, stamp_a, stamp_b) = key;
        if self.compare.tab == Some(tab_id)
            && let (Some(a), Some(second)) = (self.tabs.active_list().cloned(), self.second.as_ref())
        {
            let b = second.list.clone();
            if a.read(cx).listing_stamp().same_indices(stamp_a) {
                a.update(cx, |l, cx| l.set_compare(Some((stamp_a, marks_a)), cx));
            }
            if b.read(cx).listing_stamp().same_indices(stamp_b) {
                b.update(cx, |l, cx| l.set_compare(Some((stamp_b, marks_b)), cx));
            }
            self.compare.done = Some(key);
        }
        // Draws the marks, and compares again if the lists changed meanwhile.
        cx.notify();
    }
}
