//! Functional self-tests (`FILEMAR_BENCH_ONLY=fileops,zip,…`): scripts of steps that drive the measured window
//! frame by frame and log `OK` / `FAILED` lines like FileMan's self-tests. A step runs after a painted frame of the
//! window; it either moves on ([`Flow::Next`]) or wants to run again after the next frame ([`Flow::Wait`]) – e.g.
//! until a folder has loaded or an operation has finished. A step that waits longer than [`STEP_TIMEOUT`] fails and
//! the script goes on with the next step. What a step can do with the app is in [`Env`] (`env.rs`).

pub use super::env::Env;
use super::env::Tally;
use crate::app::Root;
use gpui::{App, WindowHandle};
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

/// A step that still waits after this long fails.
const STEP_TIMEOUT: Duration = Duration::from_secs(30);

pub enum Flow {
    Next,
    Wait,
    /// Go back this many steps (repeat a block, e.g. once per detected shell).
    Back(usize),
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
    // One frame first, like the egui version (a navigation shows in the next frame).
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

/// A step that waits while `busy` holds, up to `limit`.
pub fn wait_until<S>(limit: Duration, mut done: impl FnMut(&mut S, &mut Env) -> bool + 'static) -> StepFn<S> {
    Box::new(move |s, e| {
        let busy = !done(s, e);
        if e.wait_while(busy, limit) { Flow::Wait } else { Flow::Next }
    })
}

/// One self-test as the bench driver sees it.
pub trait Check {
    /// Runs the current step after a frame; true when the script has ended.
    fn frame(&mut self, env: Frame) -> bool;
}

/// What the driver hands to a check after a frame.
pub struct Frame<'a> {
    pub cx: &'a mut App,
    pub win: WindowHandle<Root>,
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
            cx: f.cx,
            win: f.win,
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
