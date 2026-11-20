//! The self-test's measurements as a step machine: one step after each painted frame of the measured window
//! (start, the 100k folder, sorting, filtering, frame times, command scenarios, search, functional self-tests,
//! memory). The log's line format is what `scripts/bench_compare.py` reads.

use super::frame::Frame;
use super::log::append_log;
use super::memory::{Budget, Rounds};
use super::scenarios::{self, Action, Group, SCENARIOS};
use super::{FRAME_WAIT, check, checks, folder, ms_since};
use crate::app::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::ReduceMotion;
use gpui::{App, AppContext as _, WindowHandle};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

/// Rounds of each measurement (the median and maximum are logged).
const ROUNDS: usize = 5;
/// Frames drawn for the frame time.
const FRAMES: usize = 30;
/// Frames between two rounds, for the closed tabs to go (`FILEMAR_BENCH_ROUNDS`).
const ROUND_SETTLE: usize = 20;

const SORTS: [SortKey; 4] = [SortKey::Size, SortKey::Modified, SortKey::Type, SortKey::Name];
const FILTERS: [&str; 4] = ["4", "42", "4242", ""];

enum Step {
    FirstFrame,
    StartLoaded,
    Preparing(Receiver<Result<PathBuf, String>>),
    /// Open the folder in a new tab (`round`), then wait for its first rows and the end of loading.
    NewTab {
        round: usize,
    },
    Loading {
        round: usize,
        t0: Instant,
        first: Option<f64>,
        cached: bool,
    },
    /// Away to the parent folder and back: the tab's folder cache.
    Away {
        round: usize,
    },
    Back {
        round: usize,
    },
    /// `issued`: the run time of the command issued after the previous frame; this frame shows the result.
    Sort {
        index: usize,
        issued: Option<f64>,
    },
    Filter {
        index: usize,
        issued: Option<f64>,
    },
    Frames {
        left: usize,
    },
    /// Frames after a change of the list alone (as a hover or a new thumbnail makes), not a refresh of the window.
    ListFrames {
        left: usize,
        /// Bars built before the first of these frames.
        bars: u64,
    },
    /// Action `action` of scenario `index`; `issued` as for sorting.
    Scenario {
        index: usize,
        action: usize,
        issued: Option<f64>,
    },
    /// Search the subfolders of the 100k folder; `t0` once started, with the frames looping indicators had asked
    /// for by then.
    Search {
        t0: Option<(Instant, (u32, u32))>,
    },
    /// Functional self-test `index` of [`checks::ALL`].
    Check(usize, Box<dyn check::Check>),
    /// Between two rounds (`FILEMAR_BENCH_ROUNDS`): the extra tabs closed, `left` frames to settle.
    RoundEnd {
        left: usize,
    },
    Done,
}

pub struct Bench {
    log: PathBuf,
    launched: Instant,
    step: Step,
    folder: PathBuf,
    out: String,
    samples: Vec<f64>,
    /// Samples that would have been taken with a stand-in frame (none painted in time): not measured.
    missed: usize,
    first_rows: Vec<f64>,
    complete: Vec<f64>,
    groups: Vec<Group>,
    budget: Budget,
    rounds: Rounds,
}

/// Runs `f` on the window's root and returns how long it took (ms).
fn timed(
    win: WindowHandle<Root>,
    cx: &mut App,
    f: impl FnOnce(&mut Root, &mut gpui::Window, &mut gpui::Context<Root>),
) -> f64 {
    let t0 = Instant::now();
    let _ = win.update(cx, f);
    ms_since(t0)
}

impl Bench {
    pub fn new(log: PathBuf, launched: Instant) -> Self {
        let mut out = String::new();
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let exe = std::env::current_exe().unwrap_or_default();
        let (version, build) = (filemar_core::VERSION, crate::BUILD);
        let _ = writeln!(out, "=== filemar {version} build {build} {now} ({})", exe.display());
        let (groups, unknown) = scenarios::selected();
        if !unknown.is_empty() {
            let names: Vec<&str> = scenarios::NAMES.iter().map(|(n, _)| *n).collect();
            let _ = writeln!(out, "FILEMAR_BENCH_ONLY: unknown {:?}, known: {}", unknown, names.join(", "));
        }
        Self {
            log,
            launched,
            step: Step::FirstFrame,
            folder: PathBuf::new(),
            out,
            samples: Vec::new(),
            missed: 0,
            first_rows: Vec::new(),
            complete: Vec::new(),
            groups,
            budget: Budget::default(),
            rounds: Rounds::from_env(),
        }
    }

    /// The first selected group after `after` (in the fixed order), or the end of the test.
    fn next_group(&mut self, after: Option<Group>, cx: &App) -> Step {
        // Each group's results reach the log as soon as it is done (not timed: between groups).
        self.flush();
        let order = |g: &Group| scenarios::NAMES.iter().position(|(_, n)| n == g);
        let from = after.as_ref().and_then(order);
        match self.groups.iter().copied().find(|g| order(g) > from) {
            Some(Group::Load) => Step::NewTab { round: 1 },
            Some(Group::Sort) => Step::Sort { index: 0, issued: None },
            Some(Group::Filter) => Step::Filter { index: 0, issued: None },
            Some(Group::Render) => Step::Frames { left: FRAMES },
            Some(Group::Scenario(index)) => Step::Scenario { index, action: 0, issued: None },
            Some(Group::Search) => Step::Search { t0: None },
            Some(Group::Check(index)) => match checks::ALL.get(index) {
                Some(make) => Step::Check(index, make(self.ends_process(index))),
                None => {
                    let _ = writeln!(self.out, "FAILED self-test {index} is not implemented");
                    self.next_group(Some(Group::Check(index)), cx)
                }
            },
            // Every round is measured the same way: its extra tabs closed first.
            None if self.rounds.total > 1 => Step::RoundEnd { left: ROUND_SETTLE },
            None => {
                self.memory(cx, "Memory at the end");
                self.budget.summary(&mut self.out);
                self.finish()
            }
        }
    }

    /// The next frame should come from a change of the active list alone, not from a refresh of the window.
    pub fn list_only(&self) -> bool {
        matches!(self.step, Step::ListFrames { .. })
    }

    /// Whether check `index` is the last selected group, so it may end the process itself ("windows", "exit").
    fn ends_process(&self, index: usize) -> bool {
        // In rounds every round ends with the memory check, so no check ends the process then.
        self.rounds.total == 1 && self.groups.last() == Some(&Group::Check(index))
    }

    /// Called after every painted frame of the measured window; false once the driver should stop (the process
    /// quits when everything is measured).
    pub fn after_frame(&mut self, f: Frame, win: WindowHandle<Root>, cx: &mut App) -> bool {
        let step = std::mem::replace(&mut self.step, Step::Done);
        let list = f.list.or_else(|| win.read(cx).ok().and_then(|r| r.bench_list_state(cx)));
        self.step = match step {
            Step::FirstFrame => {
                let ms = (f.painted - self.launched).as_secs_f64() * 1000.0;
                let gpu = cx.update_window(win.into(), |_, window, _| window.gpu_specs()).ok().flatten().map_or_else(
                    || "unknown GPU".to_owned(),
                    |g| {
                        [g.device_name, g.driver_name]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                );
                let software = if crate::anim::software_rendering() { ", software adapter" } else { "" };
                let _ = writeln!(
                    self.out,
                    "{:<44} {ms:7.1} ms  (renderer: GPUI on {gpu}{software})",
                    "Start until first frame"
                );
                Step::StartLoaded
            }
            Step::StartLoaded => match list {
                Some((_, true)) => Step::StartLoaded,
                _ => {
                    let ms = (f.painted - self.launched).as_secs_f64() * 1000.0;
                    let _ = writeln!(self.out, "{:<44} {ms:7.1} ms", "Start until active tab loaded");
                    self.memory(cx, "Memory after start");
                    // What was measured so far goes out now: preparing the folder can take minutes.
                    self.flush();
                    Step::Preparing(folder::prepare(self.log.clone()))
                }
            },
            Step::Preparing(rx) => match rx.try_recv() {
                Ok(Ok(folder)) => {
                    self.folder = folder;
                    Step::NewTab { round: 0 }
                }
                Ok(Err(e)) => {
                    let _ = writeln!(self.out, "ERROR: cannot create the test folder: {e}");
                    self.finish()
                }
                Err(_) => Step::Preparing(rx),
            },
            Step::NewTab { round } => {
                let t0 = Instant::now();
                let folder = self.folder.clone();
                let _ = win.update(cx, |r, window, cx| r.bench_open_tab(folder, window, cx));
                Step::Loading { round, t0, first: None, cached: false }
            }
            Step::Loading { round, t0, mut first, cached } => match list {
                Some((shown, loading)) => {
                    let at = (f.painted - t0).as_secs_f64() * 1000.0;
                    if first.is_none() && shown > 0 {
                        first = Some(at);
                    }
                    if loading || shown == 0 {
                        Step::Loading { round, t0, first, cached }
                    } else {
                        self.loaded(first.unwrap_or_default(), at, shown, cached, round, cx)
                    }
                }
                None => Step::Loading { round, t0, first, cached },
            },
            Step::Away { round } => {
                let _ = win.update(cx, |r, window, cx| r.bench_run(Cmd::ParentFolder, window, cx));
                Step::Back { round }
            }
            Step::Back { round } => match list {
                Some((_, true)) => Step::Back { round },
                _ => {
                    let t0 = Instant::now();
                    let _ = win.update(cx, |r, window, cx| r.bench_run(Cmd::Back, window, cx));
                    Step::Loading { round, t0, first: None, cached: true }
                }
            },
            Step::Sort { index, issued: None } => {
                let cmd = Cmd::SortBy(SORTS[index % SORTS.len()]);
                let ms = timed(win, cx, |r, window, cx| r.bench_run(cmd, window, cx));
                Step::Sort { index, issued: Some(ms) }
            }
            // The cost of sorting and filtering: the command plus the frame that shows its result.
            Step::Sort { index, issued: Some(ms) } => {
                self.sample(&f, ms + f.work_ms);
                if index + 1 < SORTS.len() * 2 {
                    Step::Sort { index: index + 1, issued: None }
                } else {
                    self.line("Sort 100k (size, date, type, name)");
                    self.next_group(Some(Group::Sort), cx)
                }
            }
            Step::Filter { index, issued: None } => {
                let text = FILTERS[index % FILTERS.len()];
                let ms = timed(win, cx, |r, _, cx| r.bench_filter(text, cx));
                Step::Filter { index, issued: Some(ms) }
            }
            Step::Filter { index, issued: Some(ms) } => {
                self.sample(&f, ms + f.work_ms);
                if index + 1 < FILTERS.len() * 2 {
                    Step::Filter { index: index + 1, issued: None }
                } else {
                    self.line("Filter 100k as you type (4, 42, 4242, clear)");
                    self.next_group(Some(Group::Filter), cx)
                }
            }
            Step::Frames { left } => {
                if left < FRAMES {
                    self.sample(&f, f.work_ms);
                }
                if left > 0 {
                    Step::Frames { left: left - 1 }
                } else {
                    self.line("Frame, details view of 100k");
                    Step::ListFrames { left: FRAMES, bars: crate::app::parts::bars_built() }
                }
            }
            Step::ListFrames { left, bars } => {
                if left < FRAMES {
                    self.sample(&f, f.work_ms);
                }
                if left > 0 {
                    Step::ListFrames { left: left - 1, bars }
                } else {
                    self.line("Frame after a change of the list alone");
                    let built = crate::app::parts::bars_built() - bars;
                    let verdict = if built == 0 { "OK    " } else { "FAILED" };
                    let what = format!("A change of the list alone builds no bar ({built} built in {FRAMES} frames)");
                    let _ = writeln!(self.out, "{verdict} {what}");
                    self.next_group(Some(Group::Render), cx)
                }
            }
            Step::Scenario { index, action, issued: None } => {
                let ms = timed(win, cx, |r, window, cx| match SCENARIOS[index].actions[action] {
                    Action::Run(cmd) => r.bench_run(cmd, window, cx),
                    Action::CloseDialog => r.bench_close_dialog(window, cx),
                });
                Step::Scenario { index, action, issued: Some(ms) }
            }
            Step::Scenario { index, action, issued: Some(ms) } => {
                self.sample(&f, ms + f.work_ms);
                if action + 1 < SCENARIOS[index].actions.len() {
                    Step::Scenario { index, action: action + 1, issued: None }
                } else {
                    self.line(SCENARIOS[index].label);
                    self.next_group(Some(Group::Scenario(index)), cx)
                }
            }
            Step::Search { t0: None } => {
                let _ = win.update(cx, |r, _, cx| r.bench_search("4242", cx));
                Step::Search { t0: Some((Instant::now(), crate::anim::frames_asked())) }
            }
            Step::Search { t0: Some((t0, asked)) } => {
                if win.read(cx).is_ok_and(|r| r.bench_search_running(cx)) {
                    Step::Search { t0: Some((t0, asked)) }
                } else {
                    // Live, not as of the frame: the search may have ended after it was painted.
                    let live = win.read(cx).ok().and_then(|r| r.bench_list_state(cx));
                    let (shown, _) = live.unwrap_or_default();
                    let ms = ms_since(t0);
                    let what = "Search subfolders of 100k (\"4242\")";
                    let _ = writeln!(self.out, "{what:<44} {ms:7.1} ms  ({shown} results)");
                    self.spinner_frames(asked, cx);
                    let _ = win.update(cx, |r, _, cx| r.bench_clear_find(cx));
                    self.next_group(Some(Group::Search), cx)
                }
            }
            Step::Check(index, mut script) => {
                let frame = check::Frame { cx, win, log: &self.log, out: &mut self.out, frame_ms: f.work_ms };
                if script.frame(frame) {
                    self.flush();
                    self.next_group(Some(Group::Check(index)), cx)
                } else {
                    Step::Check(index, script)
                }
            }
            Step::RoundEnd { left: ROUND_SETTLE } => {
                let _ = win.update(cx, |r, window, cx| r.bench_close_other_tabs(window, cx));
                Step::RoundEnd { left: ROUND_SETTLE - 1 }
            }
            Step::RoundEnd { left: 0 } => {
                let what = format!("Memory after round {}", self.rounds.current());
                let figure = self.memory(cx, &what);
                let tabs: usize = crate::windows::Windows::get(cx).list.iter().map(|w| w.tabs).sum();
                let lists = crate::list::FileList::live();
                let _ = writeln!(self.out, "{:<44} {lists:7} lists alive, {tabs} tabs open", "File lists");
                let last = self.rounds.is_last();
                self.rounds.finished(figure);
                if last {
                    self.rounds.summary(&mut self.out);
                    self.budget.summary(&mut self.out);
                    self.finish()
                }
                let _ = writeln!(self.out, "--- round {} of {}", self.rounds.current(), self.rounds.total);
                self.next_group(None, cx)
            }
            Step::RoundEnd { left } => Step::RoundEnd { left: left - 1 },
            Step::Done => Step::Done,
        };
        !matches!(self.step, Step::Done)
    }

    fn loaded(&mut self, first: f64, total: f64, shown: usize, cached: bool, round: usize, cx: &App) -> Step {
        let label = if cached { "back to it, tab cache" } else { "new tab" };
        if round == 0 && !cached {
            let _ = writeln!(
                self.out,
                "100k folder, first ever load: first rows {first:7.1} ms, complete {total:7.1} ms ({shown} items)"
            );
            if !self.groups.contains(&Group::Load) {
                return self.next_group(Some(Group::Load), cx);
            }
        } else {
            self.first_rows.push(first);
            self.complete.push(total);
        }
        let next = round + 1;
        match (cached, next < ROUNDS + 1) {
            (false, true) => Step::NewTab { round: next },
            (false, false) => {
                self.flush_loads(label);
                Step::Away { round: 0 }
            }
            (true, _) if next < ROUNDS => Step::Away { round: next },
            (true, _) => {
                self.flush_loads(label);
                self.next_group(Some(Group::Load), cx)
            }
        }
    }

    fn flush_loads(&mut self, label: &str) {
        self.samples = std::mem::take(&mut self.first_rows);
        self.line(&format!("100k folder ({label}): first rows"));
        self.samples = std::mem::take(&mut self.complete);
        self.line(&format!("100k folder ({label}): complete"));
    }

    /// Logs median and maximum of the collected samples and clears them.
    /// The search's spinner asks for its frames through the frame limiter: none with "Reduce motion: On", delayed
    /// ones (20 frames per second) on a software adapter with "Automatic", else at the full rate.
    fn spinner_frames(&mut self, (at_once, delayed): (u32, u32), cx: &App) {
        let (now_at_once, now_delayed) = crate::anim::frames_asked();
        let (at_once, delayed) = (now_at_once - at_once, now_delayed - delayed);
        let motion = Shared::get(cx).settings.reduce_motion;
        let (ok, expected) = match motion {
            ReduceMotion::On => (at_once == 0 && delayed == 0, "none"),
            ReduceMotion::Automatic if crate::anim::software_rendering() => {
                (at_once == 0 && delayed > 0, "only delayed ones")
            }
            _ => (at_once > 0 && delayed == 0, "only full-rate ones"),
        };
        let verdict = if ok { "OK    " } else { "FAILED" };
        let what = format!("Spinner frames with reduce motion {motion:?}: {expected}");
        let _ = writeln!(self.out, "{verdict} {what}   ({at_once} at once, {delayed} delayed)");
    }

    /// Records `ms`, measured with frame `f`; with a stand-in frame there is no frame time, so it only counts as
    /// missed.
    fn sample(&mut self, f: &Frame, ms: f64) {
        if f.stand_in {
            self.missed += 1;
        } else {
            self.samples.push(ms);
        }
    }

    fn line(&mut self, what: &str) {
        let missed = std::mem::take(&mut self.missed);
        let mut v = std::mem::take(&mut self.samples);
        if missed > 0 {
            let (n, wait) = (missed + v.len(), FRAME_WAIT.as_millis());
            let _ = writeln!(self.out, "FAILED {what}: {missed} of {n} frames not painted within {wait} ms");
        }
        if v.is_empty() {
            return;
        }
        v.sort_by(f64::total_cmp);
        let n = v.len();
        let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
        let _ = writeln!(self.out, "{what:<44} Median {median:7.1} ms   Max {:7.1} ms   (n={n})", v[n - 1]);
    }

    fn memory(&mut self, cx: &App, what: &str) -> Option<f64> {
        let shared = Shared::get(cx);
        self.budget.log(&mut self.out, shared.platform, &shared.settings, what)
    }

    fn finish(&mut self) -> ! {
        self.out.push('\n');
        self.flush();
        crate::allocator::finish_profile();
        // Without the usual exit: nothing of the test is saved.
        std::process::exit(0);
    }

    /// Appends what was logged so far to the log file (and stderr).
    fn flush(&mut self) {
        if !self.out.is_empty() {
            append_log(&self.log, &std::mem::take(&mut self.out));
        }
    }
}
