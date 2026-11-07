//! `FILEMAR_BENCH_ONLY=exit`: uses filemar first – folders in large icons with thumbnails (test pictures and the
//! user's Pictures / Downloads), quick look, shells with `FILEMAR_BENCH_SHELLS=1` – then quits the normal way and
//! checks that the exit is quick (`FILEMAR_TRACE=<log>` adds its steps). Nothing is saved in this mode. Runs its
//! exit only as the last selected self-test.

use super::super::check::{Env, StepFn, act, loaded, sleep};
use super::fs_util;
use crate::app::Request;
use crate::commands::Cmd;
use filemar_core::settings::ViewMode;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Default)]
pub struct State {
    ends: bool,
    root: PathBuf,
    folders: Vec<PathBuf>,
    next: usize,
    shells: bool,
}

impl State {
    pub fn new(ends: bool) -> Self {
        Self { ends, ..Default::default() }
    }
}

/// Test pictures (gradients) so thumbnails are made on every machine.
fn make_pictures(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    for i in 0..24u32 {
        let (w, h) = (320u32, 240u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, (i * 10) as u8, 255]);
            }
        }
        let _ = filemar_platform::image_util::save_png(&dir.join(format!("picture {i:02}.png")), w, h, rgba);
    }
}

/// Opens the next folder in a tab in large icons and gives its thumbnails time; goes back while folders are left.
fn folder_steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e: &mut Env| {
            if let Some(folder) = s.folders.get(s.next).cloned() {
                e.app.bench_open_tab(folder);
            }
        }),
        loaded(),
        act(|_, e: &mut Env| e.run(Cmd::View(ViewMode::LargeIcons))),
        sleep(Duration::from_millis(1500)),
        super::super::check::step(|s: &mut State, _| {
            s.next += 1;
            if s.next < s.folders.len() { super::super::check::Flow::Back(4) } else { super::super::check::Flow::Next }
        }),
    ]
}

pub fn steps() -> Vec<StepFn<State>> {
    let mut steps = vec![act(|s: &mut State, e: &mut Env| {
        s.root = fs_util::fresh_root("exittest");
        let pictures = s.root.join("pictures");
        make_pictures(&pictures);
        s.folders.push(pictures);
        if let Some(home) = std::env::home_dir() {
            for sub in ["Pictures", "Downloads"] {
                if home.join(sub).is_dir() {
                    s.folders.push(home.join(sub));
                }
            }
        }
        s.shells = std::env::var_os("FILEMAR_BENCH_SHELLS").is_some_and(|v| v == "1");
        e.sort_by_name();
    })];
    steps.extend(folder_steps());
    steps.extend(vec![
        act(|s: &mut State, e: &mut Env| e.app.bench_open_tab(s.folders[0].clone())),
        loaded(),
        act(|_, e: &mut Env| {
            e.select(&["picture 00.png"]);
            e.run(Cmd::QuickLook);
        }),
        sleep(Duration::from_millis(2000)),
        act(|s: &mut State, e: &mut Env| {
            e.run(Cmd::QuickLook);
            if s.shells {
                e.run(Cmd::NewShell);
                e.run(Cmd::NewShellTab);
            }
        }),
        sleep(Duration::from_millis(2000)),
        act(|s: &mut State, e: &mut Env| {
            e.run(Cmd::View(ViewMode::Details));
            let tabs = e.app.bench_tabs().tabs.len();
            let shells = if s.shells { ", 2 shells" } else { "" };
            e.note(format!("used: {} folders in large icons, quick look{shells}, {tabs} tabs", s.folders.len()));
            if !s.ends {
                e.note("the exit only runs when \"exit\" is the last self-test");
                fs_util::remove_tree(&s.root);
                return;
            }
            // The test pictures stay until the next run (the tabs still show them while filemar exits).
            e.expect_exit(&format!("Exit after use ({tabs} tabs) within the time limit"));
            e.shared.requests.push(Request::Exit);
        }),
    ]);
    steps
}
