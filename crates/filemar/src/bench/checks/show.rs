//! `FILEMAR_BENCH_ONLY=show`: screenshots next to the log, without any outside input – the item and background
//! context menus (opened with Shift+F10 like a keyboard user does), the menu bar, the command palette and every
//! settings page. Needs the CPU renderer (it can copy its frame).

use super::super::check::{Env, StepFn, act, frames, loaded};
use super::fs_util;
use crate::commands::Cmd;
use crate::prefs::Page;
use egui::{Key, Modifiers};
use std::path::PathBuf;

#[derive(Default)]
pub struct State {
    root: PathBuf,
    saved: usize,
}

/// Steps that let the window settle and save a screenshot as `<name>.png`.
fn shot(name: &'static str) -> Vec<StepFn<State>> {
    vec![
        frames(6),
        act(|_, e: &mut Env| {
            e.request_capture();
        }),
        frames(1),
        act(move |s: &mut State, e: &mut Env| {
            if e.save_capture(name) {
                s.saved += 1;
            }
        }),
    ]
}

const PAGES: [(Page, &str); 10] = [
    (Page::General, "settings-general"),
    (Page::Appearance, "settings-appearance"),
    (Page::Files, "settings-files"),
    (Page::Shell, "settings-shell"),
    (Page::Windows, "settings-windows"),
    (Page::Shortcuts, "settings-shortcuts"),
    (Page::Groups, "settings-groups"),
    (Page::Commands, "settings-commands"),
    (Page::Updates, "settings-updates"),
    (Page::About, "settings-about"),
];

pub fn steps() -> Vec<StepFn<State>> {
    let mut steps = vec![
        act(|s: &mut State, e| {
            if !e.request_capture() {
                e.note("screenshots need the CPU renderer (FILEMAR_RENDERER=cpu)");
            }
            s.root = fs_util::fresh_root("show");
            for dir in ["Documents", "Pictures"] {
                let _ = std::fs::create_dir_all(s.root.join(dir));
            }
            for file in ["notes.txt", "report.pdf", "photo.jpg"] {
                let _ = std::fs::write(s.root.join(file), file);
            }
            e.sort_by_name();
            e.app.bench_open_tab(s.root.clone());
        }),
        loaded(),
        act(|_, e| {
            e.discard_capture(); // requested above only to learn whether the renderer can capture
            e.select(&["Documents"]);
            e.key(Key::F10, Modifiers::SHIFT);
        }),
    ];
    steps.extend(shot("menu-item"));
    steps.push(act(|_, e| {
        e.key(Key::Escape, Modifiers::NONE);
        e.select(&[]);
    }));
    steps.push(frames(2));
    steps.push(act(|_, e| e.key(Key::F10, Modifiers::SHIFT)));
    steps.extend(shot("menu-background"));
    steps.push(act(|_, e| {
        e.key(Key::Escape, Modifiers::NONE);
    }));
    steps.push(frames(2));
    steps.push(act(|_, e| e.key(Key::F10, Modifiers::NONE)));
    steps.extend(shot("menu-bar"));
    steps.push(act(|_, e| {
        e.key(Key::F10, Modifiers::NONE);
        e.run(Cmd::CommandPalette);
    }));
    steps.extend(shot("command-palette"));
    steps.push(act(|_, e| e.run(Cmd::CommandPalette)));
    for (page, name) in PAGES {
        steps.push(act(move |_, e| {
            let ctx = e.ctx.clone();
            e.app.bench_open_settings(&ctx, page, e.shared);
        }));
        steps.extend(shot(name));
    }
    steps.push(act(|s: &mut State, e| {
        e.app.bench_close_dialog();
        let expected = 4 + PAGES.len();
        e.check("Screenshots saved", s.saved == expected, format!("{} of {expected}", s.saved));
        fs_util::remove_tree(&s.root);
    }));
    steps
}
