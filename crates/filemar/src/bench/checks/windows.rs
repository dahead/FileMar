//! `FILEMAR_BENCH_ONLY=windows`: maximize and restore; caption button clicks and snapping (`snap`); several windows – a new window (Ctrl+N), a tab moved to a new window, a window
//! closed on its own (listed as closed window), reopened, the session holding every open window; when it is the
//! last selected self-test, closing every window one after another ends filemar (nothing is saved in this mode).

use super::super::check::{Env, StepFn, act, frames, sleep, wait_until};
use super::fs_util;
use super::groups::{index_of, replace_tabs, strip};
use crate::commands::Cmd;
use crate::tabs::menu::TabCmd;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Default)]
pub struct State {
    /// This test is the last one: it may end the process.
    ends: bool,
    root: PathBuf,
    closed: usize,
    second: String,
    /// The window was maximized when the test started; `toggled` = the first toggle changed that.
    maximized: bool,
    toggled: bool,
    snap: super::snap::State,
}

impl State {
    pub fn new(ends: bool) -> Self {
        Self { ends, ..Default::default() }
    }
}

fn others(e: &Env) -> Vec<crate::windows::WindowInfo> {
    let own = e.own_id();
    e.windows().into_iter().filter(|w| w.id != own).collect()
}

fn summary(e: &Env) -> String {
    let windows: Vec<String> = e.windows().iter().map(|w| format!("{} ({} tabs)", w.title, w.tabs)).collect();
    format!("open={} [{}] closed={}", windows.len(), windows.join(" | "), e.shared().session.closed_windows.len())
}

/// A step that waits until `n` windows are open.
fn windows(n: usize) -> StepFn<State> {
    wait_until(Duration::from_secs(5), move |_, e: &mut Env| e.windows().len() == n)
}

fn maximized(e: &mut Env) -> bool {
    e.root(|_, window, _| window.is_maximized()).unwrap_or_default()
}

fn toggle_maximized(e: &mut Env) {
    e.root(|root, window, cx| root.toggle_maximized(window, cx));
}

/// Maximize / restore twice: the window must change its state and come back (on Windows the toolkit's own call
/// only ever maximized, so a maximized window stayed that way).
fn maximize_steps() -> Vec<StepFn<State>> {
    let changed = Duration::from_secs(3);
    vec![
        act(|s: &mut State, e| {
            s.maximized = maximized(e);
            toggle_maximized(e);
        }),
        wait_until(changed, |s: &mut State, e: &mut Env| maximized(e) != s.maximized),
        act(|s: &mut State, e| {
            s.toggled = maximized(e) != s.maximized;
            let detail = format!("maximized before: {}, now: {}", s.maximized, maximized(e));
            if s.toggled || e.shared().platform.capabilities().system_caption {
                e.check("Maximize / restore changes the window", s.toggled, detail);
            } else {
                // A tiling compositor (the headless sway) keeps its own layout.
                e.note(format!("the compositor ignored maximize / restore ({detail}); not checked"));
            }
            if s.toggled {
                toggle_maximized(e);
            }
        }),
        wait_until(changed, |s: &mut State, e: &mut Env| !s.toggled || maximized(e) == s.maximized),
        act(|s: &mut State, e| {
            if s.toggled {
                let back = maximized(e) == s.maximized;
                e.check("Again: the window is back as it was", back, format!("maximized: {}", !back ^ s.maximized));
            }
        }),
    ]
}

/// The status bar turned off and on: it spans the window again (it took only its content's width, so the items of
/// its right end followed the text at the left).
fn status_bar_steps() -> Vec<StepFn<State>> {
    let shown = |e: &mut Env| e.shared().settings.show_status_bar;
    vec![
        act(move |_, e| {
            if !shown(e) {
                e.run(Cmd::StatusBar);
            }
        }),
        frames(2),
        act(|_, e| e.run(Cmd::StatusBar)),
        frames(2),
        act(|_, e| e.run(Cmd::StatusBar)),
        frames(3),
        act(move |_, e| {
            let (w, _) = e.viewport();
            let bar = e.read(|root, _| root.bench_status_width());
            let detail = format!("status bar {bar:.0} px, window {w:.0} px");
            let ok = shown(e) && (bar - w).abs() <= 1.0;
            e.check("Status bar off and on: it spans the window", ok, detail);
        }),
    ]
}

pub fn steps() -> Vec<StepFn<State>> {
    let mut steps = maximize_steps();
    steps.extend(status_bar_steps());
    steps.extend(
        super::snap::steps()
            .into_iter()
            .map(|mut step| -> StepFn<State> { Box::new(move |s: &mut State, e: &mut Env| step(&mut s.snap, e)) }),
    );
    steps.extend(window_steps());
    steps
}

fn window_steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("windows");
            for name in ["Alpha", "Beta"] {
                let _ = std::fs::create_dir_all(s.root.join(name));
            }
            e.shared_mut(|s| s.settings.run_in_background = false); // never written in this mode
            replace_tabs(e, &s.root, &["Alpha", "Beta"]);
            s.closed = e.shared().session.closed_windows.len();
        }),
        frames(3),
        act(|_, e| {
            e.check("Start: one window with two tabs", e.windows().len() == 1 && strip(e) == "Alpha,Beta", summary(e));
            e.run(Cmd::NewWindow);
        }),
        windows(2),
        frames(3),
        act(|s: &mut State, e| {
            let other = others(e);
            s.second = other.first().map(|w| w.id.clone()).unwrap_or_default();
            e.check("Ctrl+N: a second window", other.len() == 1 && other[0].tabs >= 1, summary(e));
            let beta = index_of(e, "Beta");
            let beta = e.tab_id(beta);
            e.tab_cmd(TabCmd::MoveToNewWindow(beta));
        }),
        windows(3),
        frames(3),
        act(|s: &mut State, e| {
            // The title is the active tab's title: the full path by default ("Tab titles show the full path").
            let beta = |title: &str| std::path::Path::new(title).file_name().is_some_and(|n| n == "Beta");
            let moved = others(e).iter().any(|w| w.id != s.second && w.tabs == 1 && beta(&w.title));
            e.check("A tab moved to a new window: there, gone here", moved && strip(e) == "Alpha", summary(e));
            let second = s.second.clone();
            e.close_window(&second);
        }),
        windows(2),
        frames(2),
        act(|s: &mut State, e| {
            let listed = e.shared().session.closed_windows.len() == s.closed + 1;
            let gone = !e.windows().iter().any(|w| w.id == s.second);
            e.check("Window 2 closed on its own: listed as a closed window", listed && gone, summary(e));
            e.run(Cmd::ReopenClosedWindow);
        }),
        windows(3),
        frames(3),
        act(|s: &mut State, e| {
            let back = e.shared().session.closed_windows.len() == s.closed;
            e.check("The closed window reopened", back && e.windows().len() == 3, summary(e));
        }),
        // The session is collected 1.5 s after a change (`windows::session::SAVE_DELAY`).
        sleep(Duration::from_millis(2500)),
        act(|s: &mut State, e| {
            let saved = e.shared().session.windows.len();
            let open = e.windows().len();
            e.check("The session holds every open window", saved == open, format!("session {saved}, open {open}"));
            fs_util::remove_tree(&s.root);
            if !s.ends {
                e.note("closing every window (the app exits) only runs when \"windows\" is the last self-test");
                return;
            }
            e.expect_exit("Closing every window one after another exits filemar");
            for w in others(e) {
                e.close_window(&w.id);
            }
            let own = e.own_id();
            e.close_window(&own);
        }),
    ]
}
