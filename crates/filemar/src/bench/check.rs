//! Functional self-tests (`FILEMAR_BENCH_ONLY=fileops,zip,…`): scripts of steps that drive the measured window
//! frame by frame and log `OK` / `FAILED` lines like FileMan's self-tests. A step runs after a frame; it either
//! moves on ([`Flow::Next`]) or wants to run again after the next frame ([`Flow::Wait`]) – e.g. until a folder
//! has loaded or an operation has finished. A step that waits longer than [`STEP_TIMEOUT`] fails and the script
//! goes on with the next step.

use crate::app::{App, Shared};
use crate::render::Renderer;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A step that still waits after this long fails.
const STEP_TIMEOUT: Duration = Duration::from_secs(30);

pub enum Flow {
    Next,
    Wait,
    /// Go back this many steps (repeat a block, e.g. once per detected shell).
    Back(usize),
}

/// What a step works with: the measured window, the shared state and the log.
pub struct Env<'a> {
    pub ctx: &'a egui::Context,
    pub app: &'a mut App,
    pub shared: &'a mut Shared,
    pub renderer: &'a mut dyn Renderer,
    /// Input events handed to the window before its next frame (typing, keys).
    pub input: &'a mut Vec<egui::Event>,
    /// Time since the step started (first run).
    pub waited: Duration,
    /// How long the frame before this step took (ms).
    pub frame_ms: f64,
    /// Folder of the log file: screenshots go there.
    pub log_dir: &'a Path,
    log: &'a Path,
    out: &'a mut String,
    tally: &'a mut Tally,
}

#[derive(Clone, Copy, Default)]
struct Tally {
    ok: usize,
    failed: usize,
}

impl Env<'_> {
    /// Logs `what` as passed or failed, with `detail` (shown for both, so a log tells what was seen).
    pub fn check(&mut self, what: &str, ok: bool, detail: impl AsRef<str>) {
        let detail = detail.as_ref();
        let mark = if ok { "OK    " } else { "FAILED" };
        let _ = write!(self.out, "{mark} {what}");
        if !detail.is_empty() {
            let _ = write!(self.out, "   {}", detail.replace('\n', " | "));
        }
        self.out.push('\n');
        if ok {
            self.tally.ok += 1;
        } else {
            self.tally.failed += 1;
        }
    }

    /// A line in the log that is neither passed nor failed.
    pub fn note(&mut self, text: impl AsRef<str>) {
        let _ = writeln!(self.out, "--     {}", text.as_ref());
    }

    /// filemar is about to exit on its own: writes the log so far and arms the check that it really exits
    /// (`label`, logged by the runner once it has, or as failed after a time limit).
    pub fn expect_exit(&mut self, label: &str) {
        let Tally { ok, failed } = self.tally;
        let _ = writeln!(self.out, "-- before the exit: {ok} passed, {failed} failed");
        super::log::append_log(self.log, &std::mem::take(self.out));
        super::log::expect_exit(self.log, label.to_owned());
    }

    /// Waits while `busy` holds, up to `limit`; afterwards the step goes on (and should check the result).
    pub fn wait_while(&self, busy: bool, limit: Duration) -> bool {
        busy && self.waited < limit
    }

    /// The active tab's folder.
    pub fn active_path(&self) -> PathBuf {
        self.app.bench_tabs().active_tab().path.clone()
    }

    /// The active list's shown names in display order, its cursor item and its selected names.
    pub fn list_names(&self) -> (Vec<String>, Option<String>, Vec<String>) {
        self.app.bench_tabs().active_list().map(|l| l.bench_names()).unwrap_or_default()
    }

    /// The active list's status bar message and load error.
    pub fn list_messages(&self) -> (Option<String>, Option<String>) {
        self.app.bench_tabs().active_list().map(|l| l.bench_messages()).unwrap_or_default()
    }

    /// Selects exactly the items named `names` in the active list.
    pub fn select(&mut self, names: &[&str]) {
        if let Some(list) = self.app.bench_tabs_mut().active_list_mut() {
            list.bench_select(names);
        }
    }

    /// Sorts every list by name, ascending (the copied configuration may sort otherwise; nothing is written).
    pub fn sort_by_name(&mut self) {
        let sort = &mut self.shared.settings.sort;
        sort.key = filemar_core::listing::sort::SortKey::Name;
        sort.descending = false;
        self.shared.save_settings();
    }

    /// Runs a command like a menu or shortcut would.
    pub fn run(&mut self, cmd: crate::commands::Cmd) {
        let ctx = self.ctx.clone();
        self.app.bench_run(&ctx, cmd, self.shared);
    }

    /// The active list has read its folder.
    pub fn list_loaded(&self) -> bool {
        matches!(self.app.bench_list_state(), Some((_, false)))
    }

    /// Types `text` into the window (text events, as a keyboard would send them).
    pub fn type_text(&mut self, text: &str) {
        self.input.push(egui::Event::Text(text.to_owned()));
    }

    /// Presses and releases `key` with `modifiers`.
    pub fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.input.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
        }
    }

    /// Asks the renderer for a picture of the next frame; [`Self::save_capture`] writes it once painted. False
    /// where the renderer cannot (GPU).
    pub fn request_capture(&mut self) -> bool {
        self.renderer.capture_next_frame()
    }

    /// Drops a captured frame that is not needed.
    pub fn discard_capture(&mut self) {
        let _ = self.renderer.take_capture();
    }

    /// Writes the captured frame as `<log folder>/<name>.png`; false while no capture is there yet.
    pub fn save_capture(&mut self, name: &str) -> bool {
        let Some((w, h, rgba)) = self.renderer.take_capture() else { return false };
        let path = self.log_dir.join(format!("{name}.png"));
        match filemar_platform::image_util::save_png(&path, w, h, rgba) {
            Ok(()) => self.note(format!("PNG {}", path.display())),
            Err(e) => self.note(format!("PNG {}: {e}", path.display())),
        }
        true
    }
}

pub type StepFn<S> = Box<dyn FnMut(&mut S, &mut Env) -> Flow>;

/// Wraps a closure as a step (the closure's argument types are taken from here).
pub fn step<S>(f: impl FnMut(&mut S, &mut Env) -> Flow + 'static) -> StepFn<S> {
    Box::new(f)
}

/// A step that does `f` once and moves on.
pub fn act<S>(mut f: impl FnMut(&mut S, &mut Env) + 'static) -> StepFn<S> {
    Box::new(move |s, e| {
        f(s, e);
        Flow::Next
    })
}

/// A step that waits for `frames` frames (a command's result to show, an animation to end).
pub fn frames<S>(frames: usize) -> StepFn<S> {
    let mut left = frames;
    Box::new(move |_, _| {
        if left == 0 {
            left = frames;
            Flow::Next
        } else {
            left -= 1;
            Flow::Wait
        }
    })
}

/// A step that waits until the active list has read its folder.
pub fn loaded<S>() -> StepFn<S> {
    // One frame first: a navigation issued in the previous step starts loading in the next frame.
    let mut seen_frame = false;
    Box::new(move |_, e| {
        if !seen_frame {
            seen_frame = true;
            return Flow::Wait;
        }
        if e.list_loaded() {
            seen_frame = false;
            Flow::Next
        } else {
            Flow::Wait
        }
    })
}

/// A step that pauses for `time` (timers in the app, like the type-ahead reset).
pub fn sleep<S>(time: Duration) -> StepFn<S> {
    Box::new(move |_, e| if e.waited < time { Flow::Wait } else { Flow::Next })
}

/// One self-test as the bench driver sees it.
pub trait Check {
    /// Runs the current step after a frame; true when the script has ended.
    fn frame(&mut self, env: Frame) -> bool;
}

/// What the driver hands to a check after a frame.
pub struct Frame<'a> {
    pub ctx: &'a egui::Context,
    pub app: &'a mut App,
    pub shared: &'a mut Shared,
    pub renderer: &'a mut dyn Renderer,
    pub input: &'a mut Vec<egui::Event>,
    pub log_dir: &'a Path,
    pub log: &'a Path,
    pub out: &'a mut String,
    pub frame_ms: f64,
}

pub struct Script<S> {
    label: &'static str,
    state: S,
    steps: Vec<StepFn<S>>,
    index: usize,
    step_started: Option<Instant>,
    started: Instant,
    tally: Tally,
}

impl<S: 'static> Script<S> {
    pub fn boxed(label: &'static str, state: S, steps: Vec<StepFn<S>>) -> Box<dyn Check> {
        Box::new(Self {
            label,
            state,
            steps,
            index: 0,
            step_started: None,
            started: Instant::now(),
            tally: Tally::default(),
        })
    }
}

impl<S> Check for Script<S> {
    fn frame(&mut self, f: Frame) -> bool {
        if self.index == 0 && self.step_started.is_none() {
            let _ = writeln!(f.out, "--- {}", self.label);
            self.started = Instant::now();
        }
        let Some(step) = self.steps.get_mut(self.index) else {
            let Tally { ok, failed } = self.tally;
            let secs = self.started.elapsed().as_secs_f64();
            let _ = writeln!(f.out, "{}: {ok} passed, {failed} failed ({secs:.1} s)", self.label);
            return true;
        };
        let started = *self.step_started.get_or_insert_with(Instant::now);
        let mut env = Env {
            ctx: f.ctx,
            app: f.app,
            shared: f.shared,
            renderer: f.renderer,
            input: f.input,
            waited: started.elapsed(),
            frame_ms: f.frame_ms,
            log_dir: f.log_dir,
            log: f.log,
            out: f.out,
            tally: &mut self.tally,
        };
        let next = match step(&mut self.state, &mut env) {
            Flow::Next => Some(self.index + 1),
            Flow::Back(n) => Some(self.index.saturating_sub(n)),
            Flow::Wait if env.waited > STEP_TIMEOUT => {
                env.check(&format!("step {} finished in time", self.index + 1), false, "timeout");
                Some(self.index + 1)
            }
            Flow::Wait => None,
        };
        if let Some(next) = next {
            self.index = next;
            self.step_started = None;
        }
        false
    }
}
