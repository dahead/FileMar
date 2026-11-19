//! `FILEMAR_BENCH_ONLY=show`: the UI's popups and pages, opened without any outside input – the item and
//! background context menus (Shift+F10 like a keyboard user), the menu bar (F10), the command palette and every
//! settings page – each checked to be open and given a few frames. GPUI has no frame copy, so no PNGs are written;
//! `scripts/headless.sh shot` photographs the headless window from outside.

use super::super::check::{Env, StepFn, act, frames, loaded};
use super::fs_util;
use crate::commands::Cmd;
use crate::prefs::Page;
use std::path::PathBuf;

#[derive(Default)]
pub struct State {
    root: PathBuf,
    shown: usize,
}

/// Steps that let the window settle and check that `what` is open (`open` reads the window).
fn shown(what: &'static str, open: fn(&Env) -> bool) -> Vec<StepFn<State>> {
    vec![
        frames(6),
        act(move |s: &mut State, e: &mut Env| {
            let ok = open(e);
            if ok {
                s.shown += 1;
            }
            e.check(&format!("Shown: {what}"), ok, "");
        }),
    ]
}

fn context_menu(e: &Env) -> bool {
    e.read(|r, _| r.bench_popups().0)
}

fn menu_bar(e: &Env) -> bool {
    e.read(|r, _| r.bench_popups().1)
}

fn palette(e: &Env) -> bool {
    e.read(|r, _| r.bench_popups().2)
}

fn dialog(e: &Env) -> bool {
    e.read(|r, _| r.has_dialog())
}

const PAGES: [(Page, &str); 12] = [
    (Page::General, "settings: General"),
    (Page::Appearance, "settings: Appearance"),
    (Page::Files, "settings: Files"),
    (Page::View, "settings: View"),
    (Page::Navigation, "settings: Navigation pane"),
    (Page::Shell, "settings: Shell"),
    (Page::Windows, "settings: Windows"),
    (Page::Shortcuts, "settings: Shortcuts"),
    (Page::Commands, "settings: Commands"),
    (Page::Expert, "settings: Expert"),
    (Page::Settings, "settings: Settings"),
    (Page::About, "settings: About"),
];

pub fn steps() -> Vec<StepFn<State>> {
    let mut steps = vec![
        act(|s: &mut State, e| {
            e.note_no_capture();
            s.root = fs_util::fresh_root("show");
            for dir in ["Documents", "Pictures"] {
                let _ = std::fs::create_dir_all(s.root.join(dir));
            }
            for file in ["notes.txt", "report.pdf", "photo.jpg"] {
                let _ = std::fs::write(s.root.join(file), file);
            }
            e.sort_by_name();
            e.open_tab(s.root.clone());
        }),
        loaded(),
        act(|_, e| {
            e.select(&["Documents"]);
            e.key("shift-f10");
        }),
    ];
    steps.extend(shown("item context menu (Shift+F10)", context_menu));
    steps.push(act(|_, e| {
        e.key("escape");
        e.select(&[]);
    }));
    steps.push(frames(2));
    steps.push(act(|_, e| e.key("shift-f10")));
    steps.extend(shown("background context menu (Shift+F10)", context_menu));
    steps.push(act(|_, e| e.key("escape")));
    steps.push(frames(2));
    steps.push(act(|_, e| e.key("f10")));
    steps.extend(shown("menu bar (F10)", menu_bar));
    steps.push(act(|_, e| {
        e.key("f10");
        e.key("escape");
        e.run(Cmd::CommandPalette);
    }));
    steps.extend(shown("command palette", palette));
    steps.push(act(|_, e| e.run(Cmd::CommandPalette)));
    for (page, what) in PAGES {
        steps.push(act(move |_, e| {
            e.root(|r, window, cx| r.bench_open_settings(page, window, cx));
        }));
        steps.extend(shown(what, dialog));
    }
    steps.push(act(|s: &mut State, e| {
        e.root(|r, window, cx| r.bench_close_dialog(window, cx));
        let expected = 4 + PAGES.len();
        e.check("Everything shown", s.shown == expected, format!("{} of {expected}", s.shown));
        fs_util::remove_tree(&s.root);
    }));
    steps
}
