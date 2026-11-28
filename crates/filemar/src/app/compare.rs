//! View → Compare the two lists: marks what differs between the two halves of the shown split view, compared again
//! on a worker whenever either list's items change (sorting and filtering do not count); Edit → Select differences
//! selects what the other side lacks. The marks shown stay until new ones are ready, so nothing flickers.

use super::Root;
use super::compare_work::{ContentCache, Job, Progress};
use crate::commands::Cmd;
use crate::list::{FileList, ListingStamp};
use crate::shared::Shared;
use crate::theme::metrics as m;
use filemar_fs::compare::{CompareOptions, Comparison};
use filemar_fs::control::Control;
use futures::future::Either;
use gpui::{Context, Task, Window};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What marks are computed from: the split view (its left half), the items of both lists and the options.
type CompareKey = (u64, ListingStamp, ListingStamp, CompareOptions);

/// How often the status bar shows the byte comparison's progress.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct CompareState {
    on: bool,
    /// What the marks on screen were computed from.
    done: Option<CompareKey>,
    /// The comparison running on a worker (one at a time; a newer state is compared once it is done).
    running: Option<Running>,
    /// The split view whose lists have marks: (left, right) tab ids.
    pair: Option<(u64, u64)>,
    /// Byte and subfolder comparison results, kept between comparisons of the same two folders.
    contents: Arc<Mutex<ContentCache>>,
    /// Files below the compared folders changed (a file operation of this window): compare again even if the
    /// lists look the same.
    stale: bool,
    /// How far the compare bar is open (0 … 1, animated).
    bar: crate::anim::Anim,
    /// Where navigating together just sent the other list (its navigation event is not followed back).
    echo: Option<std::path::PathBuf>,
}

struct Running {
    key: CompareKey,
    control: Control,
    progress: Arc<Progress>,
    _task: Task<()>,
}

impl Drop for Running {
    /// A comparison no longer wanted stops reading files.
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl CompareState {
    /// Whether comparing is on (it shows only while a split view is shown).
    pub(super) fn is_on(&self) -> bool {
        self.on
    }

    /// How far the compare bar is open (0 … 1), animated towards open while `comparing`.
    pub(super) fn bar_shown(&mut self, comparing: bool, window: &mut Window, cx: &mut Context<Root>) -> f32 {
        let now = crate::anim::now();
        let duration = crate::anim::duration(m::MOTION_MOVE, Shared::get(cx).settings());
        self.bar.set(if comparing { 1.0 } else { 0.0 }, now, duration);
        let shown = self.bar.get(now, duration);
        if self.bar.is_moving(now, duration) {
            crate::anim::request_frame(window, cx);
        }
        shown
    }

    /// The × of the progress chip: the byte comparison stops, the times decide for the files left (until the lists
    /// change and they are compared again).
    pub(super) fn stop_content(&self, cx: &mut Context<Root>) {
        if let Some(running) = &self.running {
            running.control.cancel();
            cx.notify();
        }
    }
}

impl Root {
    /// Turns comparing on (splitting the active tab if needed, the left half keeps the focus) or off.
    pub(super) fn toggle_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compare.on = !self.compare.on;
        if self.compare.on && self.tabs.other_half().is_none() {
            let left = self.tabs.strip().active();
            self.toggle_split(window, cx);
            self.focus_half(left, window, cx);
        }
        cx.notify();
    }

    /// The shown split view: (left, right) tab ids.
    fn shown_pair(&self) -> Option<(u64, u64)> {
        let (left, right) = self.tabs.splits().pair_of(self.tabs.strip().tabs(), self.tabs.strip().active())?;
        Some((self.tabs.strip().tabs()[left].id(), self.tabs.strip().tabs()[right].id()))
    }

    fn list_of(&self, id: u64) -> Option<gpui::Entity<FileList>> {
        self.tabs.strip().tabs().iter().find(|t| t.id() == id).and_then(|t| t.content().list().cloned())
    }

    /// Keeps the marks of both lists up to date (before drawing; constant time unless a comparison starts).
    pub(super) fn sync_compare(&mut self, cx: &mut Context<Self>) {
        let pair = self.shown_pair();
        let wanted = self.compare.on && pair.is_some();
        // The marks belong to one split view's lists: showing another tab or turning off clears them there.
        if let Some(old) = self.compare.pair.filter(|&old| !wanted || Some(old) != pair) {
            for list in [old.0, old.1].into_iter().filter_map(|id| self.list_of(id)) {
                list.update(cx, |l, cx| {
                    l.set_compare(None, cx);
                    l.set_compare_progress(None, cx);
                });
            }
            self.compare.pair = None;
            self.compare.done = None;
            self.compare.running = None;
            self.compare.stale = false;
            // Byte and subfolder results can be one per file pair below both folders: not kept while unused. A
            // worker still running writes into its own copy, which goes when it ends.
            self.compare.contents = Arc::default();
        }
        let Some((left, right)) = pair.filter(|_| wanted) else {
            self.compare.on &= pair.is_some();
            return;
        };
        let (Some(a), Some(b)) = (self.list_of(left), self.list_of(right)) else { return };
        let tab_id = left;
        self.compare.pair = Some((left, right));
        let options = Shared::get(cx).settings().compare;
        // Other options make a running comparison (maybe a long byte comparison) pointless; changed items wait for
        // it to end.
        if self.compare.running.as_ref().is_some_and(|r| r.key.3 != options) {
            self.compare.running = None;
            self.compare_progress(None, cx);
        }
        // A folder still streaming in would be compared again for every batch: wait until both are read.
        if self.compare.running.is_some() || a.read(cx).is_loading() || b.read(cx).is_loading() {
            return;
        }
        let key = (tab_id, a.read(cx).listing_stamp(), b.read(cx).listing_stamp(), options);
        if self.compare.done == Some(key) && !self.compare.stale {
            return;
        }
        self.compare.stale = false;
        let folders = match (a.read(cx).plain_folder(), b.read(cx).plain_folder()) {
            (Some(fa), Some(fb)) => Some((fa.to_path_buf(), fb.to_path_buf())),
            _ => None,
        };
        let reads_files = options.mode == filemar_fs::compare::CompareMode::Content || options.subfolders;
        let job = Job {
            a: a.read(cx).listing_handle().0,
            b: b.read(cx).listing_handle().0,
            folders: folders.filter(|_| reads_files),
            loads: (key.1.index.load, key.2.index.load),
            reader: filemar_platform::current().dir_reader(),
            case: filemar_platform::current().path_case(),
            options,
        };
        let (control, progress, cache) = (Control::new(), Arc::new(Progress::default()), self.compare.contents.clone());
        let (tx, rx) = futures::channel::oneshot::channel();
        let (worker_control, worker_progress) = (control.clone(), progress.clone());
        crate::worker::spawn("compare", move || {
            let _ = tx.send(super::compare_work::run(job, &worker_control, &worker_progress, &cache));
        });
        let task = cx.spawn(async move |root, cx| {
            let mut rx = rx;
            loop {
                let timer = std::pin::pin!(cx.background_executor().timer(PROGRESS_INTERVAL));
                match futures::future::select(rx, timer).await {
                    Either::Left((result, _)) => {
                        let _ = root.update(cx, |root, cx| root.compare_done(key, result.ok(), cx));
                        return;
                    }
                    Either::Right((_, waiting)) => {
                        rx = waiting;
                        let shown = root.update(cx, |root, cx| {
                            let progress = root.compare.running.as_ref().and_then(|r| r.progress.get());
                            root.compare_progress(progress, cx);
                        });
                        if shown.is_err() {
                            return;
                        }
                    }
                }
            }
        });
        self.compare.running = Some(Running { key, control, progress, _task: task });
    }

    /// File operations of this window changed `folders`: the subfolder results below the compared folders are
    /// dropped and the lists compared again (a running comparison may already have read the old state).
    pub(super) fn compare_files_changed(&mut self, folders: &[std::path::PathBuf], cx: &mut Context<Self>) {
        if !Shared::get(cx).settings().compare.subfolders {
            return;
        }
        let Some((a, b)) = self.compared_lists() else { return };
        let (a, b) = (a.read(cx).folder().to_path_buf(), b.read(cx).folder().to_path_buf());
        if !folders.iter().any(|f| super::compare_work::inside(f, (&a, &b))) {
            return;
        }
        self.compare.contents.lock().unwrap_or_else(|e| e.into_inner()).forget_trees();
        self.compare.running = None;
        self.compare.stale = true;
        self.compare_progress(None, cx);
        cx.notify();
    }

    /// Shows the byte comparison's progress in the status bar of both lists.
    fn compare_progress(&mut self, progress: Option<(usize, usize)>, cx: &mut Context<Self>) {
        for list in self.shown_lists().cloned().collect::<Vec<_>>() {
            list.update(cx, |l, cx| l.set_compare_progress(progress, cx));
        }
    }

    /// The two lists while comparing: (left half, right half).
    fn compared_lists(&self) -> Option<(gpui::Entity<FileList>, gpui::Entity<FileList>)> {
        let (left, right) = self.shown_pair().filter(|_| self.compare.on)?;
        Some((self.list_of(left)?, self.list_of(right)?))
    }

    /// Copy differences → / ←: enabled while comparing, the source has differences and the target takes files.
    pub(super) fn compare_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let Cmd::CopyDifferences(to_right) = cmd else { return None };
        let Some((left, right)) = self.compared_lists() else { return Some(false) };
        let (from, to) = if to_right { (left, right) } else { (right, left) };
        let differs = from.read(cx).compare_totals().is_some_and(|c| c.only_here + c.newer + c.different > 0);
        let to = to.read(cx);
        Some(differs && to.plain_folder().is_some() && !to.is_read_only())
    }

    /// Copies what differs (only here, newer, different; folders only here as a whole) from one list into the
    /// other's folder – `to_right` from the left half into the right one. A normal copy: progress, the conflicts
    /// (the files that are older or different over there) asked, undo.
    pub(super) fn copy_differences(&mut self, to_right: bool, cx: &mut Context<Self>) {
        if self.compare_command_enabled(Cmd::CopyDifferences(to_right), cx) != Some(true) {
            return;
        }
        let Some((left, right)) = self.compared_lists() else { return };
        let (from, to) = if to_right { (left, right) } else { (right, left) };
        let Some(target) = to.read(cx).plain_folder().map(|f| f.to_path_buf()) else { return };
        let (paths, read_only) = {
            let from = from.read(cx);
            (from.difference_paths(), from.is_read_only())
        };
        self.transfer_paths_to(filemar_fs::transfer::OpKind::Copy, paths, read_only, target, cx);
    }

    /// Navigate together: the left half (with `second` the right one) went from `from` to `to`; while comparing,
    /// the other half opens its subfolder of the same name, or its parent when both went up. Its own
    /// navigation event is not followed back.
    pub(super) fn compare_follow(&mut self, second: bool, from: &Path, to: &Path, cx: &mut Context<Self>) {
        if self.compare.echo.as_deref() == Some(to) {
            self.compare.echo = None;
            return;
        }
        if !Shared::get(cx).settings().compare_navigate_together {
            return;
        }
        let Some((left, right)) = self.compared_lists() else { return };
        let other = if second { left } else { right };
        let case = filemar_platform::current().path_case();
        let same = |a: &Path, b: &Path| case.same_path(a, b);
        let target = {
            let o = other.read(cx);
            let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
            if to.parent().is_some_and(|p| same(p, from)) {
                name(to).and_then(|n| o.subfolder_named(&n, case))
            } else if from.parent().is_some_and(|p| same(p, to)) && name(o.folder()) == name(from) {
                o.folder().parent().map(Path::to_path_buf)
            } else {
                None
            }
        };
        let Some(target) = target else { return };
        self.compare.echo = Some(target.clone());
        other.update(cx, |l, cx| l.navigate(target, cx));
    }

    /// A comparison is done (`None`: its worker ended without a result): its marks go to every list whose item indices still mean the same
    /// items (they may be a little out of date; `sync_compare` compares again then).
    fn compare_done(&mut self, key: CompareKey, result: Option<Comparison>, cx: &mut Context<Self>) {
        if self.compare.running.as_ref().map(|r| r.key) != Some(key) {
            return;
        }
        self.compare.running = None;
        self.compare_progress(None, cx);
        let Some(result) = result else { return };
        let (tab_id, stamp_a, stamp_b, _) = key;
        let (marks_a, marks_b) = result.into_marks();
        if let Some((left, right)) = self.compare.pair.filter(|p| p.0 == tab_id)
            && let (Some(a), Some(b)) = (self.list_of(left), self.list_of(right))
        {
            if a.read(cx).accepts(stamp_a) {
                a.update(cx, |l, cx| l.set_compare(Some((stamp_a, marks_a)), cx));
            }
            if b.read(cx).accepts(stamp_b) {
                b.update(cx, |l, cx| l.set_compare(Some((stamp_b, marks_b)), cx));
            }
            self.compare.done = Some(key);
        }
        // Draws the marks, and compares again if the lists changed meanwhile.
        cx.notify();
    }
}
