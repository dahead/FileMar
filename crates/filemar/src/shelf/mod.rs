//! The shelf of the process (core `shelf`, kept in the session so it outlives a restart): adding to it, taking
//! items off, copying or moving it into a folder as one operation, and which of its items no longer exist. That
//! check reads the disk on a worker, never on the UI thread; it runs at the start, when the shelf opens and after
//! every finished file operation.
//!
//! The view (flyout and pinned panel) is [`view`], the bookkeeping of rows arriving and leaving [`motion`].
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

mod footer;
pub mod motion;
pub mod view;

use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::shelf::{Added, Shelf, ShelfItem};
use gpui::{App, BorrowAppContext as _, Global};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Which items no longer exist, from the last check.
#[derive(Default)]
pub struct Status {
    missing: HashSet<PathBuf>,
    /// A check runs; `again`: one more follows it (the shelf or the disk changed meanwhile).
    running: bool,
    again: bool,
    /// `Operations::finished` when the last check started (`None`: never checked).
    seen_finished: Option<u64>,
}

impl Global for Status {}

pub fn get(cx: &App) -> &Shelf {
    &Shared::get(cx).session.shelf
}

pub fn is_missing(item: &ShelfItem, cx: &App) -> bool {
    cx.try_global::<Status>().is_some_and(|s| s.missing.contains(&item.path))
}

/// How many items no longer exist.
pub fn missing_count(cx: &App) -> usize {
    let Some(status) = cx.try_global::<Status>() else { return 0 };
    get(cx).items().iter().filter(|i| status.missing.contains(&i.path)).count()
}

/// Adds `items` (path, is folder); every window shows it at once and the session is saved soon.
pub fn add(items: Vec<(PathBuf, bool)>, cx: &mut App) -> Added {
    let added = cx.update_global::<Shared, _>(|s, _| {
        let case = filemar_platform::current().path_case();
        s.session.shelf.add(items, case)
    });
    if added.added > 0 {
        changed(cx);
    }
    added
}

/// Adds paths whose kind is not known (dropped from another program): whether each is a folder is read on a worker.
pub fn add_unknown(paths: Vec<PathBuf>, cx: &mut App) {
    let task = cx
        .background_executor()
        .spawn(async move { paths.into_iter().map(|p| (p.is_dir(), p)).map(|(dir, p)| (p, dir)).collect::<Vec<_>>() });
    cx.spawn(async move |cx| {
        let items = task.await;
        cx.update(|cx| add(items, cx));
    })
    .detach();
}

/// Takes `paths` off the shelf.
pub fn remove(paths: &[PathBuf], cx: &mut App) {
    let removed = cx.update_global::<Shared, _>(|s, _| {
        let case = filemar_platform::current().path_case();
        s.session.shelf.remove(paths, case)
    });
    if removed > 0 {
        changed(cx);
    }
}

/// Takes the items off that no longer exist.
pub fn remove_missing(cx: &mut App) {
    let missing: Vec<PathBuf> =
        cx.try_global::<Status>().map(|s| s.missing.iter().cloned().collect()).unwrap_or_default();
    remove(&missing, cx);
}

pub fn clear(cx: &mut App) {
    if get(cx).is_empty() {
        return;
    }
    cx.update_global::<Shared, _>(|s, _| s.session.shelf.clear());
    changed(cx);
}

fn changed(cx: &mut App) {
    crate::windows::session::schedule_save(cx);
    cx.refresh_windows();
}

/// Whether files can go into `folder` from the shelf (no virtual folder, nothing inside an archive).
pub fn accepts(folder: &Path) -> bool {
    crate::drop::takes_items(folder)
}

/// What [`transfer`] did.
pub enum Started {
    /// The operation started.
    Ok,
    /// Every item already lies in the target folder.
    AlreadyThere,
    /// Nothing could go there (the target lies inside the items, or they are gone).
    Nothing,
}

/// Copies or moves the shelf into `target` as one operation for the window `origin` (a second one for items on a
/// server, which have their own engine). The shelf empties, except for folders the target lies in.
pub fn transfer(kind: OpKind, target: PathBuf, origin: &str, cx: &mut App) -> Started {
    let case = filemar_platform::current().path_case();
    let plan = get(cx).plan(&target, case, |i| !is_missing(i, cx));
    if plan.sources.is_empty() {
        return if plan.already_there > 0 && plan.refused.is_empty() {
            Started::AlreadyThere
        } else {
            Started::Nothing
        };
    }
    let (remote, local): (Vec<PathBuf>, Vec<PathBuf>) =
        plan.sources.into_iter().partition(|p| filemar_core::remote::is_remote(p));
    for sources in [local, remote].into_iter().filter(|s| !s.is_empty()) {
        crate::ops::start(kind, sources, Some(target.clone()), origin, cx);
    }
    let keep = plan.refused;
    cx.update_global::<Shared, _>(|s, _| {
        let gone: Vec<PathBuf> = s
            .session
            .shelf
            .items()
            .iter()
            .filter(|i| !keep.iter().any(|k| case.path_key(k) == case.path_key(&i.path)))
            .map(|i| i.path.clone())
            .collect();
        s.session.shelf.remove(&gone, case);
    });
    changed(cx);
    Started::Ok
}

/// Called while a window renders: checks the items again when an operation finished since the last check (and once
/// at the start).
pub fn follow_operations(cx: &mut App) {
    if get(cx).is_empty() {
        return;
    }
    let finished = cx.try_global::<crate::ops::Operations>().map_or(0, |o| o.finished);
    let seen = cx.try_global::<Status>().and_then(|s| s.seen_finished);
    if seen != Some(finished) {
        check(cx);
    }
}

/// Looks on a worker which items no longer exist (items on a server count as present), then repaints the windows
/// if that changed.
pub fn check(cx: &mut App) {
    if !cx.has_global::<Status>() {
        cx.set_global(Status::default());
    }
    let finished = cx.try_global::<crate::ops::Operations>().map_or(0, |o| o.finished);
    let busy = cx.update_global::<Status, _>(|s, _| {
        s.seen_finished = Some(finished);
        if s.running {
            s.again = true;
        }
        std::mem::replace(&mut s.running, true)
    });
    if busy {
        return;
    }
    let paths: Vec<PathBuf> = get(cx).items().iter().map(|i| i.path.clone()).collect();
    let work = move || {
        paths
            .into_iter()
            .filter(|p| !filemar_core::remote::is_remote(p) && std::fs::symlink_metadata(p).is_err())
            .collect::<HashSet<PathBuf>>()
    };
    crate::worker::run_app(cx, "shelf-check", work, |missing, cx| {
        let (again, changed) = cx.update_global::<Status, _>(|s, _| {
            s.running = false;
            // `None` (no thread): the missing items stay as they were.
            let changed = missing.is_some_and(|missing| {
                let changed = s.missing != missing;
                s.missing = missing;
                changed
            });
            (std::mem::take(&mut s.again), changed)
        });
        if changed {
            cx.refresh_windows();
        }
        if again {
            check(cx);
        }
    });
}
