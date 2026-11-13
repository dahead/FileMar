//! The plugins self-test's file tab part (API 0.7 / 0.8): the path of a `.fault` file typed into the address bar opens
//! the file in a tab of its own (the fault plugin's viewer), and the plugin's `navigate` to that file shows the same
//! tab again instead of opening a second one.

use super::super::check::{Env, StepFn, frames};
use super::plugins::{State, call, checked, fields, text, until};
use crate::commands::Cmd;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

fn file(s: &State) -> PathBuf {
    s.root.join("doc.fault")
}

/// The number of tabs and whether the active tab shows a file.
fn file_tab(e: &Env) -> (usize, bool) {
    e.read(|r, _| r.bench_file_tab())
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    let tabs = Rc::new(Cell::new(0));
    v.push(checked(|s, e| {
        let _ = std::fs::write(file(s), "fault text");
        e.run(Cmd::EnterAddress);
    }));
    v.push(frames(2));
    v.push(checked(|s, e| {
        let path = text(&file(s));
        e.root(|r, _, cx| r.bench_address_text(&path, cx));
        e.press("enter");
    }));
    v.push(until(Duration::from_secs(5), |s, e| s.off || file_tab(e).1));
    let count = tabs.clone();
    v.push(checked(move |s, e| {
        let ((n, is_file), path) = (file_tab(e), e.active_path());
        let ok = is_file && path == file(s);
        e.check("A file a plugin shows opens in a tab of its own from the address bar", ok, path.display().to_string());
        count.set(n);
        e.run(Cmd::PreviousTab);
    }));
    v.push(frames(2));
    call(
        v,
        |s| fields(&["navigate-tab", &text(&file(s))]),
        |s, e| e.check("navigate to a file: the call is taken", s.reply.ok, s.reply.text()),
    );
    v.push(until(Duration::from_secs(5), |s, e| s.off || file_tab(e).1));
    v.push(checked(move |s, e| {
        let ((n, is_file), path) = (file_tab(e), e.active_path());
        let ok = is_file && path == file(s) && n == tabs.get();
        let detail = format!("{} tabs (before {}), {}", n, tabs.get(), path.display());
        e.check("navigate to a file already open shows its tab, no second one", ok, detail);
        e.run(Cmd::CloseTab);
    }));
}
