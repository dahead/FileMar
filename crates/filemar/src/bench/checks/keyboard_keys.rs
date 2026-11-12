//! The shortcuts part of `FILEMAR_BENCH_ONLY=keyboard`: the shortcut editor refuses keys the window keeps for itself
//! (Tab), and a status text names the shortcut the user set, not the default one. Test folder
//! `<temp>/filemar-keyboardtest`.

use super::super::check::{Env, StepFn, act, frames, loaded};
use super::fs_util;
use super::keyboard::State;
use crate::commands::{Cmd, keymap};
use crate::prefs::{Page, SettingsDialog};

/// The shortcut given to Paste for the test.
const PASTE: &str = "ctrl-shift-v";

fn set_paste(e: &mut Env, shortcut: Option<&str>) {
    e.shared_mut(|s| {
        match shortcut {
            Some(keys) => s.settings.shortcuts.insert(keymap::id(Cmd::Paste), keys.to_owned()),
            None => s.settings.shortcuts.remove(&keymap::id(Cmd::Paste)),
        };
        s.save_settings();
    });
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|_, e: &mut Env| {
            e.root(|r, window, cx| r.bench_open_settings(Page::Shortcuts, window, cx));
        }),
        frames(2),
        act(|s: &mut State, e| {
            s.before = Some(e.shared().settings.clone());
            if let Some(d) = e.read(|r, _| r.bench_dialog_as::<SettingsDialog>()) {
                d.update(e.cx, |d, _| d.bench_shortcuts().bench_record(Cmd::Refresh));
            }
            e.press("tab");
        }),
        frames(1),
        act(|s: &mut State, e| {
            let refused =
                e.read(|r, cx| r.bench_dialog_as::<SettingsDialog>().map(|d| d.read(cx).bench_refused())).flatten();
            let unchanged = s.before.as_ref().is_some_and(|b| b.shortcuts == e.shared().settings.shortcuts);
            let ok = refused.is_some() && unchanged;
            e.check("The shortcut editor refuses Tab (the window keeps it)", ok, refused.unwrap_or_default());
            e.root(|r, window, cx| r.bench_close_dialog(window, cx));
            let root = fs_util::fresh_root("keyboardtest");
            let _ = std::fs::write(root.join("a.txt"), "a");
            e.open_tab(root);
        }),
        loaded(),
        act(|_, e: &mut Env| {
            set_paste(e, Some(PASTE));
            e.select(&["a.txt"]);
            e.run(Cmd::Copy);
        }),
        frames(1),
        act(|_, e: &mut Env| {
            let message = e.list_messages().0.unwrap_or_default();
            let named = message.contains(&keymap::label(keymap::parse(PASTE).expect("a shortcut")));
            e.check("The copy message names the user's Paste shortcut", named, &message);
            set_paste(e, None);
        }),
    ]
}
