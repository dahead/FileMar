//! The text field and modality part of `FILEMAR_BENCH_ONLY=keyboard`: Ctrl+Z / Ctrl+Y undo and redo typing word by
//! word, Alt+Left in the address bar goes back, the tab bar's overlay keeps F10 and Tab to itself, and a dialog that
//! a new one replaces gets its cancel answer. Test folder `<temp>/filemar-keyboardtest`.

use super::super::check::{Env, StepFn, act, frames, loaded};
use super::fs_util;
use super::keyboard::State;
use crate::commands::Cmd;
use crate::dialogs::confirm::Confirm;
use crate::dialogs::pattern_select::PatternSelect;
use gpui::AppContext as _;
use std::rc::Rc;

fn pattern_text(e: &mut Env) -> String {
    e.read(|r, cx| r.bench_dialog_as::<PatternSelect>().map(|d| d.read(cx).bench_text(cx))).unwrap_or_default()
}

/// Opens "Open {n} files?" (0 opens, 1 cancels) or the exit question (2 cancels); the answer goes to `slot`.
fn question(e: &mut Env, exit: bool, slot: Rc<std::cell::Cell<Option<usize>>>) {
    e.root(|r, window, cx| {
        let q = cx.new(|cx| if exit { Confirm::exit_while_busy(2, cx) } else { Confirm::open_files(3, cx) });
        r.open_confirm(q, move |_, i, _, _| slot.set(Some(i)), window, cx);
    });
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|_, e: &mut Env| e.run(Cmd::SelectByPattern)),
        frames(2),
        act(|_, e: &mut Env| e.type_text("abc def")),
        frames(1),
        act(|_, e: &mut Env| e.key("ctrl-z")),
        frames(1),
        act(|_, e: &mut Env| {
            let text = pattern_text(e);
            e.check("Ctrl+Z in a text field undoes the last word", text == "abc", &text);
            e.key("ctrl-z");
            e.key("ctrl-y");
        }),
        frames(1),
        act(|_, e: &mut Env| {
            let text = pattern_text(e);
            e.check("Ctrl+Z again, then Ctrl+Y redoes the first word", text == "abc", &text);
            e.key("ctrl-shift-z");
        }),
        frames(1),
        act(|_, e: &mut Env| {
            let text = pattern_text(e);
            e.check("Ctrl+Shift+Z redoes the second word", text == "abc def", &text);
            e.press("escape");
            let root = fs_util::fresh_root("keyboardtest");
            let _ = std::fs::create_dir_all(root.join("sub"));
            e.open_tab(root);
        }),
        loaded(),
        act(|s: &mut State, e| {
            s.folder = e.active_path();
            let sub = s.folder.join("sub");
            e.root(|r, _, cx| r.go(sub, cx));
        }),
        loaded(),
        act(|_, e: &mut Env| e.run(Cmd::EnterAddress)),
        frames(2),
        act(|_, e: &mut Env| {
            let contexts = e.focus_contexts();
            e.check("Ctrl+L puts the keyboard into the address bar", contexts.contains("TextInput"), contexts);
            e.press("alt-left");
        }),
        loaded(),
        act(|s: &mut State, e| {
            let path = e.active_path();
            e.check("Alt+Left in the address bar goes back", path == s.folder, path.display().to_string());
            e.press("escape");
        }),
        // The address bar hands the focus back when it notices the Esc; the question comes after that.
        frames(2),
        act(|_, e: &mut Env| {
            e.root(|r, window, cx| r.bench_show_close_question(window, cx));
        }),
        frames(2),
        act(|s: &mut State, e| {
            s.bar_shown = e.read(|r, _| Some(r.bench_menu_bar().0)).unwrap_or(false);
            e.press("f10");
            e.press("tab");
        }),
        frames(1),
        act(|s: &mut State, e| {
            let (shown, keyboard, _) = e.read(|r, _| Some(r.bench_menu_bar())).unwrap_or((false, None, None));
            let contexts = e.focus_contexts();
            e.check(
                "F10 does nothing while the tab bar's question is open",
                shown == s.bar_shown && keyboard.is_none(),
                "",
            );
            e.check("Tab stays inside the tab bar's question", contexts.contains("Dialog"), contexts);
            e.press("escape");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let open = e.read(|r, _| Some(r.bench_overlay_open())).unwrap_or(true);
            e.check("Esc closes the tab bar's question", !open, "");
            s.answer.set(None);
            question(e, false, s.answer.clone());
        }),
        frames(2),
        act(|s: &mut State, e| {
            s.second.set(None);
            question(e, true, s.second.clone());
        }),
        frames(2),
        act(|s: &mut State, e| {
            let first = s.answer.get();
            e.check("A dialog replaced by another one gets its cancel answer", first == Some(1), format!("{first:?}"));
            e.press("escape");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let second = s.second.get();
            e.check("The new dialog answers by itself", second == Some(2), format!("{second:?}"));
        }),
    ]
}
