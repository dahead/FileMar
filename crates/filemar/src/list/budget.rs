//! Memory budget for the listings nobody sees: the folder caches of all
//! lists and the listings of lists that are not on screen (background tabs) together stay within
//! [`RETAINED_BYTES`], across all windows. Over it, the least recently shown go first: a cached folder is dropped
//! (going back reads it again), a background tab keeps its folder, selection and scroll position and reads the
//! folder again when it is shown. The lists on screen are never touched (the window layer says which they are:
//! [`count_shown_with`]). Ordinary folders are tiny next to the budget; it only bites when several very large
//! folders are open.

use super::FileList;
use super::geom::V2;
use gpui::{App, EntityId, Global, WeakEntity};
use std::time::Instant;

/// Bytes the listings that are not on screen may keep, all lists of the process together.
pub(crate) const RETAINED_BYTES: usize = 32 << 20;

/// The lists of the process.
#[derive(Default)]
pub(crate) struct ListBudget {
    lists: Vec<WeakEntity<FileList>>,
    scheduled: bool,
    /// The lists every window shows now (the window layer's, [`count_shown_with`]).
    shown: Option<fn(&App) -> Vec<EntityId>>,
}

/// Installs how the budget learns which lists the windows show (once, at the start).
pub(crate) fn count_shown_with(shown: fn(&App) -> Vec<EntityId>, cx: &mut App) {
    cx.default_global::<ListBudget>().shown = Some(shown);
}

impl Global for ListBudget {}

/// A background tab's listing that was dropped: what it showed comes back with the next read.
pub(super) struct Unloaded {
    scroll: V2,
    selected: Vec<String>,
}

/// Something a list keeps that is not on screen.
enum Kept {
    /// The cached folder stashed at this time.
    Cached(Instant),
    /// The list's own listing (the list is not on screen).
    Current,
}

struct Retained {
    list: WeakEntity<FileList>,
    kept: Kept,
    /// When it was last on screen.
    at: Instant,
    bytes: usize,
}

/// Adds a new list to the budget.
pub(super) fn register(list: WeakEntity<FileList>, cx: &mut App) {
    cx.default_global::<ListBudget>().lists.push(list);
}

/// A list read a folder: checks the budget once the current update is over (several loads ending in one frame
/// check once).
pub(super) fn check(cx: &mut App) {
    let budget = cx.default_global::<ListBudget>();
    if std::mem::replace(&mut budget.scheduled, true) {
        return;
    }
    cx.defer(enforce);
}

fn enforce(cx: &mut App) {
    let budget = cx.default_global::<ListBudget>();
    budget.scheduled = false;
    budget.lists.retain(|l| l.upgrade().is_some());
    let lists = budget.lists.clone();
    // Without the window layer's answer every list could be on screen.
    let Some(shown) = budget.shown else { return };
    let shown = shown(cx);
    let mut kept = Vec::new();
    for weak in lists {
        if let Some(list) = weak.upgrade() {
            list.read(cx).retained(&weak, shown.contains(&list.entity_id()), &mut kept);
        }
    }
    let mut total: usize = kept.iter().map(|r| r.bytes).sum();
    if total <= RETAINED_BYTES {
        return;
    }
    kept.sort_by_key(|r| r.at);
    for r in kept {
        if total <= RETAINED_BYTES {
            break;
        }
        let Some(list) = r.list.upgrade() else { continue };
        let freed = list.update(cx, |l, _| match r.kept {
            Kept::Cached(at) => l.drop_cached(at),
            Kept::Current => l.unload(),
        });
        total = total.saturating_sub(if freed { r.bytes } else { 0 });
    }
}

impl FileList {
    /// What this list keeps off screen, for [`enforce`]: its cached folders, and its listing when not `shown`.
    fn retained(&self, me: &WeakEntity<FileList>, shown: bool, out: &mut Vec<Retained>) {
        for s in &self.cache {
            let bytes = s.heap_bytes();
            out.push(Retained { list: me.clone(), kept: Kept::Cached(s.stashed), at: s.stashed, bytes });
        }
        if !shown && self.unloaded.is_none() && !self.core.listing().is_empty() {
            let bytes = self.core.listing().heap_bytes() + self.core.shown().capacity() * size_of::<u32>();
            out.push(Retained { list: me.clone(), kept: Kept::Current, at: self.shown_at, bytes });
        }
    }

    /// Drops the cached folder stashed at `at`; whether it was still there.
    fn drop_cached(&mut self, at: Instant) -> bool {
        let before = self.cache.len();
        self.cache.retain(|s| s.stashed != at);
        self.cache.len() != before
    }

    /// Drops the listing of this list (not on screen), keeping folder, selection and scroll position for the read
    /// when it is shown again ([`Self::reload_unloaded`]). A list still reading, showing search results or renaming
    /// keeps its items; returns whether the listing was dropped.
    fn unload(&mut self) -> bool {
        if self.loader.is_some() || self.search.is_some() || self.rename.is_some() || self.core.listing().is_empty() {
            return false;
        }
        let selected = self
            .core
            .sel()
            .in_order(self.core.shown().view())
            .map(|i| self.core.listing().name(i).to_owned())
            .collect();
        self.unloaded = Some(Unloaded { scroll: self.core.viewport().scroll().offset, selected });
        self.cancel_folder_sizes();
        self.take_listing();
        *self.core.shown_mut().order_mut() = Vec::new();
        *self.core.shown_mut().view_mut() = Vec::new();
        self.core.sel_mut().reset(0);
        self.compare = Default::default();
        self.reset_names();
        self.stale = true;
        true
    }

    /// Whether the listing was dropped for the budget and is read again when the list is shown.
    pub(crate) fn is_unloaded(&self) -> bool {
        self.unloaded.is_some()
    }

    /// Shown again after [`Self::unload`]: reads the folder (streamed, like a first visit) and restores the
    /// selection and scroll position once it is read. Returns whether the list was unloaded.
    pub(super) fn reload_unloaded(&mut self) -> bool {
        let Some(u) = self.unloaded.take() else { return false };
        self.stale = false;
        if self.reselect.is_none() {
            self.reselect = Some(u.selected);
        }
        self.start_loading(false);
        self.core.viewport_mut().scroll_mut().after_load = Some(u.scroll);
        true
    }

    /// Navigating away from an unloaded list: there is nothing to cache. Returns whether the list was unloaded.
    pub(super) fn forget_unloaded(&mut self) -> bool {
        let unloaded = self.unloaded.take().is_some();
        if unloaded {
            self.stale = false;
        }
        unloaded
    }
}
