//! View → Compare the two lists: marks what differs between the two halves of the shown split view, compared again
//! on a worker whenever either list's items change (sorting and filtering do not count); Edit → Select differences
//! selects what the other side lacks. The marks shown stay until new ones are ready, so nothing flickers.
//! [`CompareSession`] is the window's part for comparing: it owns Compare lists, Copy differences, Compare files and
//! Replace with hard links.

use super::Root;
use super::compare;
use super::external::TransferSources;
use super::file_ops;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::workspace::{self, Workspace};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::list::{FileList, ListPane, ListingStamp};
use crate::tabs::{Half, SplitPair, TabId};
use filemar_fs::compare::{CompareOptions, Comparison, ListsJob, PairCache, Progress, ProgressCount, ReadId, Sides};
use filemar_fs::control::Control;
use filemar_fs::path::{ItemAccess, Place};
use filemar_fs::transfer::TransferMode;
use filemar_ui_base::theme::metrics as m;
use futures::future::Either;
use gpui::{App, Context, Entity, Task, Window};
use std::sync::Arc;
use std::time::Duration;

/// What marks are computed from: the split view (its left half), the items of both lists (`a` the left one) and the
/// options.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CompareKey {
    split: TabId,
    stamps: Sides<ListingStamp>,
    options: CompareOptions,
}

/// How often the status bar shows the byte comparison's progress.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct CompareSession {
    on: bool,
    /// What the marks on screen were computed from.
    done: Option<CompareKey>,
    /// The comparison running on a worker (one at a time; a newer state is compared once it is done).
    running: Option<Running>,
    /// The split view whose lists have marks.
    pair: Option<SplitPair>,
    /// Byte and subfolder comparison results, kept between comparisons of the same two folders.
    contents: Arc<PairCache>,
    /// Files below the compared folders changed (a file operation of this window): compare again even if the
    /// lists look the same.
    stale: bool,
    /// How far the compare bar is open (0 … 1, animated).
    bar: filemar_ui_base::anim::Anim,
    /// Where navigating together just sent the other list (its navigation event is not followed back).
    echo: Option<Place>,
}

struct Running {
    key: CompareKey,
    control: Control,
    progress: Arc<ProgressCount>,
    _task: Task<()>,
}

impl Drop for Running {
    /// A comparison no longer wanted stops reading files.
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl CompareSession {
    /// Whether comparing is on (it shows only while a split view is shown).
    pub(super) fn is_on(&self) -> bool {
        self.on
    }

    /// How far the compare bar is open (0 … 1), animated towards open while `comparing`.
    pub(super) fn bar_shown(&mut self, comparing: bool, window: &mut Window, cx: &mut Context<Root>) -> f32 {
        let now = filemar_ui_base::anim::now();
        let duration = filemar_ui_base::anim::duration(m::MOTION_MOVE, SettingsStore::read(cx));
        self.bar.set(if comparing { 1.0 } else { 0.0 }, now, duration);
        let shown = self.bar.get(now, duration);
        if self.bar.is_moving(now, duration) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
        shown
    }

    /// The × of the progress chip: the byte comparison stops, the times decide for the files left (until the lists
    /// change and they are compared again).
    pub(super) fn stop_content(&mut self, wcx: &mut WinCx<'_, '_>) {
        if let Some(running) = &self.running {
            running.control.cancel();
            wcx.request(WindowRequest::Notify);
        }
    }
}

impl CompareSession {
    /// Turns comparing on (splitting the active tab if needed, the left half keeps the focus) or off.
    fn toggle(&mut self, wcx: &mut WinCx<'_, '_>) {
        self.on = !self.on;
        let tabs = wcx.read.tabs();
        if self.on && tabs.other_half().is_none() {
            let left = tabs.strip().active();
            wcx.later(workspace::at, Workspace::toggle_split);
            wcx.later(workspace::at, move |w, wcx| w.focus_half(left, wcx));
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Keeps the marks of both lists up to date (before drawing; constant time unless a comparison starts).
    pub(super) fn sync(&mut self, read: WinRead<'_>, cx: &mut Context<Root>) {
        let pair = shown_pair(read);
        let wanted = self.on && pair.is_some();
        // The marks belong to one split view's lists: showing another tab or turning off clears them there.
        if let Some(old) = self.pair.filter(|&old| !wanted || Some(old) != pair) {
            for list in old.both().into_iter().filter_map(|id| list_of(read, id)) {
                list.update(cx, |l, cx| {
                    l.set_compare(None, cx);
                    l.set_compare_progress(None, cx);
                });
            }
            self.pair = None;
            self.done = None;
            self.running = None;
            self.stale = false;
            // Byte and subfolder results can be one per file pair below both folders: not kept while unused. A
            // worker still running writes into its own copy, which goes when it ends.
            self.contents = Arc::default();
        }
        let Some(shown) = pair.filter(|_| wanted) else {
            self.on &= pair.is_some();
            return;
        };
        let (Some(a), Some(b)) = (list_of(read, shown.left), list_of(read, shown.right)) else { return };
        self.pair = Some(shown);
        let options = SettingsStore::read(cx).search.compare;
        // Other options make a running comparison (maybe a long byte comparison) pointless; changed items wait for
        // it to end.
        if self.running.as_ref().is_some_and(|r| r.key.options != options) {
            self.running = None;
            show_progress(read, None, cx);
        }
        // A folder still streaming in would be compared again for every batch: wait until both are read.
        if self.running.is_some() || a.read(cx).is_loading() || b.read(cx).is_loading() {
            return;
        }
        let stamps = Sides::new(a.read(cx).listing_stamp(), b.read(cx).listing_stamp());
        let key = CompareKey { split: shown.left, stamps, options };
        if self.done == Some(key) && !self.stale {
            return;
        }
        self.stale = false;
        let folders = match (a.read(cx).plain_folder(), b.read(cx).plain_folder()) {
            (Some(fa), Some(fb)) => Some(Sides::new(fa.clone(), fb.clone())),
            _ => None,
        };
        let job = ListsJob {
            listings: Sides::new(a.read(cx).listing_handle().0, b.read(cx).listing_handle().0),
            folders,
            reads: stamps.map(|stamp| ReadId::new(stamp.index.load)),
            reader: filemar_platform::current().dir_reader(),
            case: filemar_platform::current().path_case(),
            options,
        };
        let (control, progress, cache) = (Control::new(), Arc::new(ProgressCount::default()), self.contents.clone());
        let (tx, rx) = futures::channel::oneshot::channel();
        let (worker_control, worker_progress) = (control.clone(), progress.clone());
        filemar_ui_base::worker::spawn("compare", move || {
            let _ = tx.send(filemar_fs::compare::compare_lists(&job, &worker_control, &worker_progress, &cache));
        });
        let task = cx.spawn(async move |root, cx| {
            let mut rx = rx;
            loop {
                let timer = std::pin::pin!(cx.background_executor().timer(PROGRESS_INTERVAL));
                match futures::future::select(rx, timer).await {
                    Either::Left((result, _)) => {
                        let _ = root.update(cx, |root, cx| {
                            let (c, read) = compare::at(root);
                            c.finished(key, result.ok(), read, cx);
                        });
                        return;
                    }
                    Either::Right((_, waiting)) => {
                        rx = waiting;
                        let shown = root.update(cx, |root, cx| {
                            let (c, read) = compare::at(root);
                            let progress = c.running.as_ref().and_then(|r| r.progress.get());
                            show_progress(read, progress, cx);
                        });
                        if shown.is_err() {
                            return;
                        }
                    }
                }
            }
        });
        self.running = Some(Running { key, control, progress, _task: task });
    }

    /// File operations of this window changed `folders`: the subfolder results below the compared folders are
    /// dropped and the lists compared again (a running comparison may already have read the old state).
    pub(super) fn files_changed(&mut self, folders: &[std::path::PathBuf], read: WinRead<'_>, cx: &mut Context<Root>) {
        if !SettingsStore::read(cx).search.compare.subfolders {
            return;
        }
        let Some((a, b)) = self.compared_lists(read) else { return };
        let (a, b) = (a.read(cx).folder().to_path_buf(), b.read(cx).folder().to_path_buf());
        if !folders.iter().any(|f| filemar_fs::compare::inside(f, Sides::new(a.as_path(), b.as_path()))) {
            return;
        }
        self.contents.forget_trees();
        self.running = None;
        self.stale = true;
        show_progress(read, None, cx);
        cx.notify();
    }

    /// The two lists while comparing: (left half, right half).
    fn compared_lists(&self, read: WinRead<'_>) -> Option<(Entity<FileList>, Entity<FileList>)> {
        let shown = shown_pair(read).filter(|_| self.on)?;
        Some((list_of(read, shown.left)?, list_of(read, shown.right)?))
    }

    /// Copies what differs (only here, newer, different; folders only here as a whole) from the other list into
    /// the folder of half `to`'s list. A normal copy: progress, the conflicts (the files that are older or different
    /// over there) asked, undo.
    fn copy_differences(&mut self, to: Half, wcx: &mut WinCx<'_, '_>) {
        if self.enabled(Cmd::CopyDifferences(to), wcx.read, wcx.cx) != Some(true) {
            return;
        }
        let Some(lists) = self.compared_lists(wcx.read) else { return };
        let (to, from) = to.split(lists);
        let Some(target) = to.read(wcx.cx).plain_folder().cloned().map(Place::Folder) else { return };
        let sources = {
            let from = from.read(wcx.cx);
            let access = ItemAccess::removable_if(from.place_is(Place::takes_items));
            TransferSources { items: from.difference_items(), access }
        };
        wcx.later(file_ops::at, move |t, wcx| t.transfer_items_to(TransferMode::Copy, sources, target, wcx));
    }

    /// Navigate together: half `moved` went from `from` to `to`; while comparing, the other half opens its subfolder
    /// of the same name, or its parent when both went up. Its own navigation event is not followed back.
    pub(super) fn follow(&mut self, moved: Half, from: &Place, to: &Place, read: WinRead<'_>, cx: &mut Context<Root>) {
        if self.echo.as_ref() == Some(to) {
            self.echo = None;
            return;
        }
        if !SettingsStore::read(cx).search.compare_navigate_together {
            return;
        }
        let (Some(lists), Some(ids)) = (self.compared_lists(read), shown_pair(read)) else {
            return;
        };
        let (_, other) = moved.split(lists);
        let other_id = ids.tab(moved.other());
        let case = filemar_platform::current().path_case();
        let target = {
            let o = other.read(cx);
            if to.parent(false).is_some_and(|p| p.same(from, case)) {
                to.name().and_then(|n| o.subfolder_named(n, case))
            } else if from.parent(false).is_some_and(|p| p.same(to, case))
                && o.place().and_then(Place::name) == from.name()
            {
                o.place().and_then(|p| p.parent(false))
            } else {
                None
            }
        };
        let Some(target) = target else { return };
        self.echo = Some(target.clone());
        if let Some(pane) = pane_of(read, other_id) {
            pane.update(cx, |p, cx| p.navigate(target, cx));
        }
    }

    /// A comparison is done (`None`: its worker ended without a result): its marks go to every list whose item
    /// indices still mean the same items (they may be a little out of date; `sync` compares again then).
    fn finished(&mut self, key: CompareKey, result: Option<Comparison>, read: WinRead<'_>, cx: &mut Context<Root>) {
        if self.running.as_ref().is_none_or(|r| r.key != key) {
            return;
        }
        self.running = None;
        show_progress(read, None, cx);
        let Some(result) = result else { return };
        let Sides { a: stamp_a, b: stamp_b } = key.stamps;
        let Sides { a: marks_a, b: marks_b } = result.into_marks();
        if let Some(shown) = self.pair.filter(|p| p.left == key.split)
            && let (Some(a), Some(b)) = (list_of(read, shown.left), list_of(read, shown.right))
        {
            if a.read(cx).accepts(stamp_a) {
                a.update(cx, |l, cx| l.set_compare(Some((stamp_a, marks_a)), cx));
            }
            if b.read(cx).accepts(stamp_b) {
                b.update(cx, |l, cx| l.set_compare(Some((stamp_b, marks_b)), cx));
            }
            self.done = Some(key);
        }
        // Draws the marks, and compares again if the lists changed meanwhile.
        cx.notify();
    }
}

impl CommandTarget for CompareSession {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::CompareLists => self.toggle(wcx),
            Cmd::CopyDifferences(to) => self.copy_differences(to, wcx),
            Cmd::CompareFiles => self.compare_files(wcx),
            Cmd::ReplaceWithHardLinks => self.replace_with_hard_links(wcx),
            _ => {}
        }
    }

    /// Copy differences → / ←: enabled while comparing, the source has differences and the target takes files;
    /// comparing files and hard links read the active list.
    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        let to = match cmd {
            Cmd::CopyDifferences(to) => to,
            // Files only: folders and server items gray it out.
            Cmd::CompareFiles => return read.active_list().map(|l| l.read(cx).can_compare_files()),
            Cmd::ReplaceWithHardLinks => {
                return read.active_list().map(|l| l.read(cx)).map(|l| l.in_compare_view() && l.has_selection());
            }
            _ => return None,
        };
        let Some(lists) = self.compared_lists(read) else { return Some(false) };
        let (to, from) = to.split(lists);
        let differs = from.read(cx).compare_totals().is_some_and(|c| c.only_here + c.newer + c.different > 0);
        let to = to.read(cx);
        Some(differs && to.plain_folder().is_some() && to.place_is(Place::takes_items))
    }

    fn checked(&self, cmd: Cmd, read: WinRead<'_>, _: &App) -> Option<bool> {
        (cmd == Cmd::CompareLists).then(|| self.on && read.tabs().other_half().is_some())
    }
}

/// The shown split view.
fn shown_pair(read: WinRead<'_>) -> Option<SplitPair> {
    let tabs = read.tabs();
    let (left, right) = tabs.splits().pair_of(tabs.strip().tabs(), tabs.strip().active())?;
    Some(SplitPair { left: tabs.strip().tabs()[left].id(), right: tabs.strip().tabs()[right].id() })
}

/// The list of the tab with this id.
fn list_of(read: WinRead<'_>, id: TabId) -> Option<Entity<FileList>> {
    read.tabs().strip().tabs().iter().find(|t| t.id() == id).and_then(|t| t.content().list().cloned())
}

/// The list's pane of the tab with this id.
fn pane_of(read: WinRead<'_>, id: TabId) -> Option<Entity<ListPane>> {
    read.tabs().strip().tabs().iter().find(|t| t.id() == id).and_then(|t| t.content().pane().cloned())
}

/// Shows the byte comparison's progress in the status bar of both shown lists.
fn show_progress(read: WinRead<'_>, progress: Option<Progress>, cx: &mut Context<Root>) {
    for list in read.shown_lists() {
        list.update(cx, |l, cx| l.set_compare_progress(progress, cx));
    }
}

pub(super) use super::actions::compare_at as at;
