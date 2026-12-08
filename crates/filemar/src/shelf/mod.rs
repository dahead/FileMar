//! The shelf of the process (core `shelf`, kept in the session so it outlives a restart): adding to it, taking
//! items off, copying or moving it into a folder as one operation, and which of its items no longer exist. That
//! check reads the disk on a worker, never on the UI thread; it runs at the start, when the shelf opens and after
//! every finished file operation.

use crate::app_state::session_store::SessionStore;
use crate::ops::FinishSeq;
use filemar_core::session::WindowId;
use filemar_core::shelf::{Added, Shelf, ShelfItem};
use filemar_fs::listing::{ItemKind, stat_std};
use filemar_fs::path::{Item, ItemPath, LocalPath, Place};
use filemar_fs::transfer::TransferMode;
use gpui::{App, BorrowAppContext as _, Global};
use std::collections::HashSet;
use std::path::PathBuf;

/// Which items no longer exist, from the last check.
#[derive(Default)]
pub(crate) struct Status {
    missing: HashSet<LocalPath>,
    check: Check,
    /// `Operations::finished` when the last check started (`None`: never checked).
    seen_finished: Option<FinishSeq>,
}

impl Global for Status {}

/// The check for items that no longer exist.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Check {
    #[default]
    Idle,
    /// A worker reads the disk; `again`: one more check follows it (the shelf or the disk changed meanwhile).
    Running { again: bool },
}

impl Check {
    /// A check is wanted: whether one has to start now. While one runs it is noted to follow.
    fn request(&mut self) -> bool {
        let start = *self == Check::Idle;
        *self = Check::Running { again: !start };
        start
    }

    /// The running check ended: whether one more has to follow.
    fn finish(&mut self) -> bool {
        matches!(std::mem::take(self), Check::Running { again: true })
    }
}

pub(crate) fn get(cx: &App) -> &Shelf {
    &SessionStore::read(cx).shelf
}

/// Whether the shelf item at `path` no longer exists (an item on a server counts as present).
pub(crate) fn is_missing(path: &ItemPath, cx: &App) -> bool {
    let missing = |s: &Status| path.local().is_some_and(|p| s.missing.contains(p));
    cx.try_global::<Status>().is_some_and(missing)
}

/// How many items no longer exist.
pub(crate) fn missing_count(cx: &App) -> usize {
    get(cx).items().iter().filter(|i| is_missing(&i.path, cx)).count()
}

/// Adds `items` (those on this computer or a server; an item inside an archive cannot go on the shelf); every window
/// shows it at once and the session is saved soon.
pub(crate) fn add(items: Vec<Item>, cx: &mut App) -> Added {
    let items: Vec<ShelfItem> =
        items.into_iter().filter_map(|i| Some(ShelfItem::new(crate::archive::item_path(&i.path)?, i.kind))).collect();
    let added = SessionStore::change(cx, |s| {
        let case = filemar_platform::current().path_case();
        s.shelf.add(items, case)
    });
    if added.added > 0 {
        changed(cx);
    }
    added
}

/// Adds paths whose kind is not known (dropped from another program): their kinds are read on a worker.
pub(crate) fn add_unknown(paths: Vec<PathBuf>, cx: &mut App) {
    let item = |p: PathBuf| Item { kind: stat_std(&p).map_or(ItemKind::File, |m| m.kind), path: p };
    let task = cx.background_executor().spawn(async move { paths.into_iter().map(item).collect() });
    cx.spawn(async move |cx| {
        let items = task.await;
        cx.update(|cx| add(items, cx));
    })
    .detach();
}

/// Takes `paths` off the shelf.
pub(crate) fn remove(paths: &[ItemPath], cx: &mut App) {
    let removed = SessionStore::change(cx, |s| {
        let case = filemar_platform::current().path_case();
        s.shelf.remove(paths, case)
    });
    if removed > 0 {
        changed(cx);
    }
}

/// Takes the items off that no longer exist.
pub(crate) fn remove_missing(cx: &mut App) {
    let missing: Vec<ItemPath> =
        cx.try_global::<Status>().map(|s| s.missing.iter().cloned().map(ItemPath::Local).collect()).unwrap_or_default();
    remove(&missing, cx);
}

pub(crate) fn clear(cx: &mut App) {
    if get(cx).is_empty() {
        return;
    }
    SessionStore::change(cx, |s| s.shelf.clear());
    changed(cx);
}

fn changed(cx: &mut App) {
    crate::window_list::schedule_save(cx);
    cx.refresh_windows();
}

/// What [`transfer`] did.
pub(crate) enum Started {
    /// The operation started.
    Ok,
    /// Every item already lies in the target folder.
    AlreadyThere,
    /// Nothing could go there (the target lies inside the items, or they are gone).
    Nothing,
}

/// Copies or moves the shelf into `target` as one operation for the window `origin` (a second one for items on a
/// server, which have their own engine). The shelf empties, except for folders the target lies in. Only a folder on
/// this computer or a server takes the items.
pub(crate) fn transfer(mode: TransferMode, target: &Place, origin: &WindowId, cx: &mut App) -> Started {
    let case = filemar_platform::current().path_case();
    let Some(target) = target.item_path() else { return Started::Nothing };
    let plan = get(cx).plan(&target, case, |i| !is_missing(&i.path, cx));
    if plan.sources.is_empty() {
        return if plan.already_there > 0 && plan.refused.is_empty() {
            Started::AlreadyThere
        } else {
            Started::Nothing
        };
    }
    let (local, remote): (Vec<ItemPath>, Vec<ItemPath>) = plan.sources.into_iter().partition(ItemPath::is_local);
    for sources in [local, remote].into_iter().filter(|s| !s.is_empty()) {
        crate::ops::transfer(mode, sources, target.clone(), origin, cx);
    }
    let keep = plan.refused;
    SessionStore::change(cx, |s| {
        let gone: Vec<ItemPath> = s
            .shelf
            .items()
            .iter()
            .filter(|i| !keep.iter().any(|k| k.same(&i.path, case)))
            .map(|i| i.path.clone())
            .collect();
        s.shelf.remove(&gone, case);
    });
    changed(cx);
    Started::Ok
}

/// Called while a window renders: checks the items again when an operation finished since the last check (and once
/// at the start).
pub(crate) fn follow_operations(cx: &mut App) {
    if get(cx).is_empty() {
        return;
    }
    let finished = cx.try_global::<crate::ops::Operations>().map_or(FinishSeq::default(), |o| o.handover().finished());
    let seen = cx.try_global::<Status>().and_then(|s| s.seen_finished);
    if seen != Some(finished) {
        check(cx);
    }
}

/// Looks on a worker which items no longer exist (items on a server count as present), then repaints the windows
/// if that changed.
pub(crate) fn check(cx: &mut App) {
    if !cx.has_global::<Status>() {
        cx.set_global(Status::default());
    }
    let finished = cx.try_global::<crate::ops::Operations>().map_or(FinishSeq::default(), |o| o.handover().finished());
    let start = cx.update_global::<Status, _>(|s, _| {
        s.seen_finished = Some(finished);
        s.check.request()
    });
    if !start {
        return;
    }
    let paths: Vec<LocalPath> = get(cx).items().iter().filter_map(|i| i.path.local().cloned()).collect();
    let work =
        move || paths.into_iter().filter(|p| std::fs::symlink_metadata(p).is_err()).collect::<HashSet<LocalPath>>();
    filemar_ui_base::worker::run_app(cx, "shelf-check", work, |missing, cx| {
        let (again, changed) = cx.update_global::<Status, _>(|s, _| {
            let again = s.check.finish();
            // `None` (no thread): the missing items stay as they were.
            let changed = missing.is_some_and(|missing| {
                let changed = s.missing != missing;
                s.missing = missing;
                changed
            });
            (again, changed)
        });
        if changed {
            cx.refresh_windows();
        }
        if again {
            check(cx);
        }
    });
}
