//! `FILEMAR_BENCH_ONLY=windows`: several windows – a new window (Ctrl+N), a tab moved to a new window, a window
//! closed on its own (listed as closed window), reopened, the session holding every open window; when it is the
//! last selected self-test, closing every window one after another ends filemar (nothing is saved in this mode).

use super::super::check::{Env, Flow, StepFn, act, frames, sleep, step};
use super::fs_util;
use super::groups::{index_of, strip};
use crate::app::Request;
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
}

impl State {
    pub fn new(ends: bool) -> Self {
        Self { ends, ..Default::default() }
    }
}

fn others(e: &Env) -> Vec<crate::app::WindowInfo> {
    let own = e.app.id.clone();
    e.shared.windows.iter().filter(|w| w.id != own).cloned().collect()
}

fn summary(e: &Env) -> String {
    let windows: Vec<String> = e.shared.windows.iter().map(|w| format!("{} ({} tabs)", w.title, w.tabs)).collect();
    format!("open={} [{}] closed={}", windows.len(), windows.join(" | "), e.shared.session.closed_windows.len())
}

/// A step that waits until `n` windows are open.
fn windows(n: usize) -> StepFn<State> {
    step(move |_, e: &mut Env| {
        let waiting = e.shared.windows.len() != n;
        if e.wait_while(waiting, Duration::from_secs(5)) { Flow::Wait } else { Flow::Next }
    })
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("windows");
            for name in ["Alpha", "Beta"] {
                let _ = std::fs::create_dir_all(s.root.join(name));
            }
            e.shared.settings.keep_running_in_tray = false; // never written in this mode
            let tabs = e.app.bench_tabs_mut();
            let old: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
            for name in ["Alpha", "Beta"] {
                let end = tabs.tabs.len();
                tabs.open(s.root.join(name), Some(end), None, false);
            }
            tabs.close_many(&old);
            s.closed = e.shared.session.closed_windows.len();
        }),
        frames(3),
        act(|_, e| {
            e.check(
                "Start: one window with two tabs",
                e.shared.windows.len() == 1 && strip(e) == "Alpha,Beta",
                summary(e),
            );
            e.run(Cmd::NewWindow);
        }),
        windows(2),
        frames(3),
        act(|s: &mut State, e| {
            let other = others(e);
            s.second = other.first().map(|w| w.id.clone()).unwrap_or_default();
            e.check("Ctrl+N: a second window", other.len() == 1 && other[0].tabs >= 1, summary(e));
            e.app.apply_tab_cmd(TabCmd::MoveToNewWindow(index_of(e, "Beta")));
        }),
        windows(3),
        frames(3),
        act(|s: &mut State, e| {
            let moved = others(e).iter().any(|w| w.id != s.second && w.tabs == 1 && w.title == "Beta");
            e.check("A tab moved to a new window: there, gone here", moved && strip(e) == "Alpha", summary(e));
            e.shared.requests.push(Request::CloseWindow(s.second.clone()));
        }),
        windows(2),
        frames(2),
        act(|s: &mut State, e| {
            let listed = e.shared.session.closed_windows.len() == s.closed + 1;
            let gone = !e.shared.windows.iter().any(|w| w.id == s.second);
            e.check("Window 2 closed on its own: listed as a closed window", listed && gone, summary(e));
            e.run(Cmd::ReopenClosedWindow);
        }),
        windows(3),
        frames(3),
        act(|s: &mut State, e| {
            let back = e.shared.session.closed_windows.len() == s.closed;
            e.check("The closed window reopened", back && e.shared.windows.len() == 3, summary(e));
        }),
        // The session is written at most once a second while it changes.
        sleep(Duration::from_millis(1500)),
        act(|s: &mut State, e| {
            let saved = e.shared.session.windows.len();
            let open = e.shared.windows.len();
            e.check("The session holds every open window", saved == open, format!("session {saved}, open {open}"));
            fs_util::remove_tree(&s.root);
            if !s.ends {
                e.note("closing every window (the app exits) only runs when \"windows\" is the last self-test");
                return;
            }
            e.expect_exit("Closing every window one after another exits filemar");
            for w in others(e) {
                e.shared.requests.push(Request::CloseWindow(w.id));
            }
            let own = e.app.id.clone();
            e.shared.requests.push(Request::CloseWindow(own));
        }),
    ]
}
