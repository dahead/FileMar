//! `FILEMAR_BENCH_ONLY=keyboard`: dialogs by keyboard. Tab reaches every button of a question and never leaves the
//! dialog, Enter clicks the focused button; in the settings Tab reaches the check boxes, Space toggles one while
//! Enter leaves it alone, and the page scrolls to the focused control; a plugin's long list scrolls with the
//! highlighted entry; then the menus (`keyboard_menus.rs`), shortcuts (`keyboard_keys.rs`), text fields
//! and modality (`keyboard_fields.rs`). The keys go into this window only (dispatched key
//! presses and releases).

use super::super::check::{Env, StepFn, act, frames};
use crate::dialogs::confirm::Confirm;
use crate::dialogs::plugin_dialog::PluginDialog;
use crate::prefs::{Page, SettingsDialog};
use filemar_core::settings::Settings;
use filemar_plugin_api::abi::DIALOG_CHOICE;
use filemar_plugin_host::client::Dialog;
use gpui::AppContext as _;
use std::cell::Cell;
use std::rc::Rc;

/// Entries of the plugin's list in the test.
const CHOICES: usize = 60;

#[derive(Default)]
pub struct State {
    /// The answer of the open question.
    pub(super) answer: Rc<Cell<Option<usize>>>,
    /// The answer of a second question (fields part).
    pub(super) second: Rc<Cell<Option<usize>>>,
    /// The folder a test started in (fields part).
    pub(super) folder: std::path::PathBuf,
    /// The settings before Space toggled a check box.
    pub(super) before: Option<Settings>,
    /// Menu bar titles seen in order (menus part).
    pub(super) titles: Vec<&'static str>,
    /// Key presses so far while looking for something (menus part).
    pub(super) tries: usize,
    /// Whether the menu bar was shown before Alt and a click (menus part).
    pub(super) bar_shown: bool,
}

/// Opens "2 file operations are still running" (three buttons; the last one, "Keep filemar open", cancels).
fn open_question(s: &mut State, e: &mut Env) {
    s.answer.set(None);
    let answer = s.answer.clone();
    e.root(|r, window, cx| {
        let question = cx.new(|cx| Confirm::exit_while_busy(2, cx));
        r.open_confirm(question, move |_, i, _, _| answer.set(Some(i)), window, cx);
    });
}

fn in_dialog(e: &mut Env) -> (bool, String) {
    let contexts = e.focus_contexts();
    (contexts.contains("Dialog"), contexts)
}

fn settings_offset(e: &mut Env) -> f32 {
    e.read(|r, cx| r.bench_dialog_as::<SettingsDialog>().map(|d| d.read(cx).bench_scroll_offset()).unwrap_or(-1.0))
}

pub fn steps() -> Vec<StepFn<State>> {
    let mut steps = dialog_steps();
    steps.extend(super::keyboard_menus::steps());
    steps.extend(super::keyboard_keys::steps());
    steps.extend(super::keyboard_fields::steps());
    steps
}

fn dialog_steps() -> Vec<StepFn<State>> {
    vec![
        // A question: Tab, Tab, Enter answers the second button.
        act(|s: &mut State, e| open_question(s, e)),
        frames(2),
        act(|_, e| e.press("tab")),
        frames(1),
        act(|_, e| e.press("tab")),
        frames(1),
        act(|_, e| {
            let contexts = e.focus_contexts();
            e.check("Tab twice focuses a button of the question", contexts.contains("Button"), contexts);
            e.press("enter");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let answer = s.answer.get();
            e.check("Enter clicks the focused second button", answer == Some(1), format!("{answer:?}"));
            open_question(s, e);
        }),
        frames(2),
        // Tab and Shift+Tab go round the three buttons without leaving the dialog.
        act(|_, e| {
            let mut stayed = true;
            let mut seen = String::new();
            for key in ["tab", "tab", "tab", "tab", "tab", "shift-tab", "shift-tab", "shift-tab", "shift-tab"] {
                e.press(key);
                let (inside, contexts) = in_dialog(e);
                stayed &= inside && contexts.contains("Button");
                if !inside {
                    seen = contexts;
                }
            }
            e.check("Tab and Shift+Tab stay on the question's buttons", stayed, seen);
            e.press("escape");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let answer = s.answer.get();
            e.check("Esc answers the cancel button", answer == Some(2), format!("{answer:?}"));
            e.root(|r, window, cx| r.bench_open_settings(Page::Files, window, cx));
        }),
        frames(3),
        // The settings: Tab to the first check box; Space toggles it, Enter does not.
        act(|s: &mut State, e| {
            let mut reached = false;
            for _ in 0..40 {
                e.press("tab");
                if e.focus_contexts().contains("Toggle") {
                    reached = true;
                    break;
                }
            }
            let contexts = e.focus_contexts();
            e.check("Tab reaches a check box in the settings", reached, contexts);
            s.before = Some(e.shared().settings.clone());
            e.press("space");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let changed = s.before.as_ref() != Some(&e.shared().settings);
            e.check("Space toggles the focused check box", changed, "");
            e.press("space");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let restored = s.before.as_ref() == Some(&e.shared().settings);
            e.check("Space again toggles it back", restored, "");
            e.press("enter");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let same = s.before.as_ref() == Some(&e.shared().settings);
            e.check("Enter on a check box does not toggle it", same, "");
            for _ in 0..60 {
                e.press("tab");
            }
        }),
        frames(3),
        act(|_, e| {
            let offset = settings_offset(e);
            let (inside, contexts) = in_dialog(e);
            e.check(
                "Tab through the settings scrolls the page to the focused control",
                offset > 0.0,
                format!("{offset} px"),
            );
            e.check("Tab stays inside the settings", inside, contexts);
            e.root(|r, window, cx| r.bench_close_dialog(window, cx));
            let dialog = Dialog {
                kind: DIALOG_CHOICE,
                title: "Pick one".into(),
                choices: (1..=CHOICES).map(|i| format!("Entry {i}")).collect(),
                ..Dialog::default()
            };
            e.root(|r, window, cx| {
                let view = cx.new(|cx| PluginDialog::new(dialog, 0, "self-test", "Self-test".into(), window, cx));
                r.open_plugin_dialog(view, |_, _, _, _| {}, window, cx);
            });
        }),
        frames(2),
        // A plugin's long list: Down moves the highlight, the list follows it.
        act(|_, e| {
            for _ in 0..25 {
                e.press("down");
            }
        }),
        frames(3),
        act(|_, e| {
            let state = e.read(|r, cx| {
                r.bench_dialog_as::<PluginDialog>()
                    .map(|d| (d.read(cx).bench_choice(), d.read(cx).bench_choices_offset()))
            });
            let ok = state.is_some_and(|(choice, offset)| choice == 25 && offset > 0.0);
            e.check("A long list of a plugin scrolls to the highlighted entry", ok, format!("{state:?}"));
            e.press("escape");
        }),
        frames(2),
        act(|_, e| {
            let open = e.read(|r, _| r.bench_dialog_as::<PluginDialog>().is_some());
            e.check("Esc closes the plugin's list", !open, "");
        }),
    ]
}
