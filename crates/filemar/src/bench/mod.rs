//! Self-test and benchmark mode: `FILEMAR_BENCH=<log file>` measures the start, a folder with 100,000 files (new
//! tab, from the tab's folder cache), sorting, filtering, frame times and memory in the first window, appends the
//! results to the log and quits without saving settings or session. The folder is `FILEMAR_BENCH_DIR` or
//! `<temp>/filemar-bench-100k` (created once, not timed). `FILEMAR_BENCH_ONLY=sort,zoom,…` runs only those groups
//! ([`scenarios::NAMES`]). FileMan has the same mode (`FILEMAN_BENCH`); see `docs/bench-mode.md`.

mod check;
mod checks;
mod folder;
mod scenarios;

use scenarios::{Action, Group, SCENARIOS};

use crate::app::{App, Shared};
use crate::commands::Cmd;
use crate::render::Renderer;
use filemar_core::listing::sort::SortKey;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

/// Rounds of each measurement (the median and maximum are logged).
const ROUNDS: usize = 5;
/// Frames drawn for the frame time.
const FRAMES: usize = 30;

pub fn log_path() -> Option<PathBuf> {
    std::env::var_os("FILEMAR_BENCH").filter(|v| !v.is_empty()).map(PathBuf::from)
}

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
    /// `issued`: the command ran after the previous frame; this frame shows the result.
    Sort {
        index: usize,
        issued: bool,
    },
    Filter {
        index: usize,
        issued: bool,
    },
    Frames {
        left: usize,
    },
    /// Action `action` of scenario `index`; `issued` as for sorting.
    Scenario {
        index: usize,
        action: usize,
        issued: bool,
    },
    /// Search the subfolders of the 100k folder; `t0` once started.
    Search {
        t0: Option<Instant>,
    },
    /// Functional self-test `index` of [`checks::ALL`].
    Check(usize, Box<dyn check::Check>),
    Done,
}

pub struct Bench {
    log: PathBuf,
    launched: Instant,
    step: Step,
    folder: PathBuf,
    out: String,
    samples: Vec<f64>,
    first_rows: Vec<f64>,
    complete: Vec<f64>,
    groups: Vec<Group>,
    /// Input events for the measured window's next frame (functional self-tests type and press keys).
    input: Vec<egui::Event>,
}

const SORTS: [SortKey; 4] = [SortKey::Size, SortKey::Modified, SortKey::Type, SortKey::Name];
const FILTERS: [&str; 4] = ["4", "42", "4242", ""];

impl Bench {
    pub fn new(log: PathBuf, launched: Instant) -> Self {
        let mut out = String::new();
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let exe = std::env::current_exe().unwrap_or_default();
        let _ = writeln!(out, "=== filemar {} {now} ({})", filemar_core::VERSION, exe.display());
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
            first_rows: Vec::new(),
            complete: Vec::new(),
            groups,
            input: Vec::new(),
        }
    }

    /// The first selected group after `after` (in the fixed order), or the end of the test.
    fn next_group(&mut self, after: Option<Group>, shared: &Shared) -> Step {
        let order = |g: &Group| scenarios::NAMES.iter().position(|(_, n)| n == g);
        let from = after.as_ref().and_then(order);
        match self.groups.iter().copied().find(|g| order(g) > from) {
            Some(Group::Load) => Step::NewTab { round: 1 },
            Some(Group::Sort) => Step::Sort { index: 0, issued: false },
            Some(Group::Filter) => Step::Filter { index: 0, issued: false },
            Some(Group::Render) => Step::Frames { left: FRAMES },
            Some(Group::Scenario(index)) => Step::Scenario { index, action: 0, issued: false },
            Some(Group::Search) => Step::Search { t0: None },
            Some(Group::Check(index)) => match checks::ALL.get(index) {
                Some(make) => Step::Check(index, make(self.ends_process(index))),
                None => {
                    let _ = writeln!(self.out, "FAILED self-test {index} is not implemented");
                    self.next_group(Some(Group::Check(index)), shared)
                }
            },
            None => {
                self.memory(shared, "Memory at the end");
                self.finish()
            }
        }
    }

    /// Whether check `index` is the last selected group, so it may end the process itself ("windows", "exit").
    fn ends_process(&self, index: usize) -> bool {
        self.groups.last() == Some(&Group::Check(index))
    }

    /// Input events for the measured window's next frame.
    pub fn take_input(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.input)
    }

    /// Called after every frame of the measured window with the time the frame took; returns true when the
    /// window must draw again, and quits the process when everything is measured.
    pub fn after_frame(
        &mut self,
        ctx: &egui::Context,
        app: &mut App,
        shared: &mut Shared,
        renderer: &mut dyn Renderer,
        frame_ms: f64,
    ) -> bool {
        let step = std::mem::replace(&mut self.step, Step::Done);
        self.step = match step {
            Step::FirstFrame => {
                let ms = ms_since(self.launched);
                let _ = writeln!(
                    self.out,
                    "{:<44} {ms:7.1} ms  (renderer: {})",
                    "Start until first frame",
                    app.bench_renderer()
                );
                Step::StartLoaded
            }
            Step::StartLoaded => match app.bench_list_state() {
                Some((_, true)) => Step::StartLoaded,
                _ => {
                    let ms = ms_since(self.launched);
                    let _ = writeln!(self.out, "{:<44} {ms:7.1} ms", "Start until active tab loaded");
                    self.memory(shared, "Memory after start");
                    Step::Preparing(folder::prepare())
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
                Err(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    Step::Preparing(rx)
                }
            },
            Step::NewTab { round } => {
                app.bench_open_tab(self.folder.clone());
                Step::Loading { round, t0: Instant::now(), first: None, cached: false }
            }
            Step::Loading { round, t0, mut first, cached } => match app.bench_list_state() {
                Some((shown, loading)) => {
                    if first.is_none() && shown > 0 {
                        first = Some(ms_since(t0));
                    }
                    if loading || shown == 0 {
                        Step::Loading { round, t0, first, cached }
                    } else {
                        self.loaded(first.unwrap_or_default(), ms_since(t0), shown, cached, round, shared)
                    }
                }
                None => Step::Loading { round, t0, first, cached },
            },
            Step::Away { round } => {
                app.bench_run(ctx, Cmd::ParentFolder, shared);
                Step::Back { round }
            }
            Step::Back { round } => match app.bench_list_state() {
                Some((_, true)) => Step::Back { round },
                _ => {
                    app.bench_run(ctx, Cmd::Back, shared);
                    Step::Loading { round, t0: Instant::now(), first: None, cached: true }
                }
            },
            Step::Sort { index, issued: false } => {
                app.bench_run(ctx, Cmd::SortBy(SORTS[index % SORTS.len()]), shared);
                Step::Sort { index, issued: true }
            }
            // Sorting and filtering happen within the next frame: its time is the cost.
            Step::Sort { index, issued: true } => {
                self.samples.push(frame_ms);
                if index + 1 < SORTS.len() * 2 {
                    Step::Sort { index: index + 1, issued: false }
                } else {
                    self.line("Sort 100k (size, date, type, name)");
                    self.next_group(Some(Group::Sort), shared)
                }
            }
            Step::Filter { index, issued: false } => {
                app.bench_filter(FILTERS[index % FILTERS.len()], ctx.input(|i| i.time), shared);
                Step::Filter { index, issued: true }
            }
            Step::Filter { index, issued: true } => {
                self.samples.push(frame_ms);
                if index + 1 < FILTERS.len() * 2 {
                    Step::Filter { index: index + 1, issued: false }
                } else {
                    self.line("Filter 100k as you type (4, 42, 4242, clear)");
                    self.next_group(Some(Group::Filter), shared)
                }
            }
            Step::Frames { left } => {
                if left < FRAMES {
                    self.samples.push(frame_ms);
                }
                if left > 0 {
                    Step::Frames { left: left - 1 }
                } else {
                    self.line("Frame, details view of 100k");
                    self.next_group(Some(Group::Render), shared)
                }
            }
            Step::Scenario { index, action, issued: false } => {
                match SCENARIOS[index].actions[action] {
                    Action::Run(cmd) => app.bench_run(ctx, cmd, shared),
                    Action::CloseDialog => app.bench_close_dialog(),
                }
                Step::Scenario { index, action, issued: true }
            }
            Step::Scenario { index, action, issued: true } => {
                self.samples.push(frame_ms);
                if action + 1 < SCENARIOS[index].actions.len() {
                    Step::Scenario { index, action: action + 1, issued: false }
                } else {
                    self.line(SCENARIOS[index].label);
                    self.next_group(Some(Group::Scenario(index)), shared)
                }
            }
            Step::Search { t0: None } => {
                app.bench_search("4242", shared);
                Step::Search { t0: Some(Instant::now()) }
            }
            Step::Search { t0: Some(t0) } => {
                if app.bench_search_running() {
                    Step::Search { t0: Some(t0) }
                } else {
                    let (shown, _) = app.bench_list_state().unwrap_or_default();
                    let ms = ms_since(t0);
                    let _ = writeln!(
                        self.out,
                        "{:<44} {ms:7.1} ms  ({shown} results)",
                        "Search subfolders of 100k (\"4242\")"
                    );
                    app.bench_filter("", ctx.input(|i| i.time), shared);
                    self.next_group(Some(Group::Search), shared)
                }
            }
            Step::Check(index, mut script) => {
                let log_dir = self.log.parent().map(PathBuf::from).unwrap_or_default();
                let frame = check::Frame {
                    ctx,
                    app,
                    shared,
                    renderer,
                    input: &mut self.input,
                    log_dir: &log_dir,
                    out: &mut self.out,
                    frame_ms,
                };
                if script.frame(frame) {
                    self.flush();
                    self.next_group(Some(Group::Check(index)), shared)
                } else {
                    Step::Check(index, script)
                }
            }
            Step::Done => Step::Done,
        };
        true
    }

    fn loaded(&mut self, first: f64, total: f64, shown: usize, cached: bool, round: usize, shared: &Shared) -> Step {
        let label = if cached { "back to it, tab cache" } else { "new tab" };
        if round == 0 && !cached {
            let _ = writeln!(
                self.out,
                "100k folder, first ever load: first rows {first:7.1} ms, complete {total:7.1} ms ({shown} items)"
            );
            if !self.groups.contains(&Group::Load) {
                return self.next_group(Some(Group::Load), shared);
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
                self.next_group(Some(Group::Load), shared)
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
    fn line(&mut self, what: &str) {
        let mut v = std::mem::take(&mut self.samples);
        if v.is_empty() {
            return;
        }
        v.sort_by(f64::total_cmp);
        let n = v.len();
        let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
        let _ = writeln!(self.out, "{what:<44} Median {median:7.1} ms   Max {:7.1} ms   (n={n})", v[n - 1]);
    }

    fn memory(&mut self, shared: &Shared, what: &str) {
        if let Some((now, peak)) = shared.platform.memory_usage() {
            let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
            let _ = writeln!(self.out, "{what:<44} {:7.1} MB   (peak {:.1} MB)", mb(now), mb(peak));
        }
    }

    fn finish(&mut self) -> ! {
        self.out.push('\n');
        self.flush();
        // Without the usual exit: nothing of the test is saved.
        std::process::exit(0);
    }

    /// Appends what was logged so far to the log file (and stderr).
    fn flush(&mut self) {
        append_log(&self.log, &std::mem::take(&mut self.out));
    }
}

/// Appends `text` to the log file and prints it to stderr.
pub(crate) fn append_log(log: &std::path::Path, text: &str) {
    use std::io::Write;
    let written =
        std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| f.write_all(text.as_bytes()));
    if let Err(e) = written {
        eprintln!("cannot write {}: {e}", log.display());
    }
    eprint!("{text}");
}

fn ms_since(t0: Instant) -> f64 {
    t0.elapsed().as_secs_f64() * 1000.0
}
