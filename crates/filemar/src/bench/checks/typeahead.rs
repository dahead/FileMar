//! `FILEMAR_BENCH_ONLY=typeahead`: typing in the large icons, details and list views jumps to the matching item;
//! repeating a letter cycles, a pause or Esc starts a new input. The keys go into this window only (egui input
//! events, one character per frame like a fast typist). Test folder `<temp>/filemar-typeahead`.

use super::super::check::{Env, Flow, StepFn, act, frames, loaded, sleep, step};
use super::fs_util;
use crate::commands::Cmd;
use filemar_core::settings::ViewMode;
use std::path::PathBuf;
use std::time::Duration;

const FOLDERS: [&str; 7] = ["# Alt", "Apps", "Bash", "Readme folder", "Recordings", "repos", "Tools"];
/// Longer than the type-ahead reset (`theme::metrics::TYPE_AHEAD_RESET`).
const PAUSE: Duration = Duration::from_millis(1200);

#[derive(Default)]
pub struct State {
    root: PathBuf,
}

/// A step that types `text`, one character per frame.
fn type_text(text: &'static str) -> StepFn<State> {
    let mut sent = 0;
    step(move |_, e: &mut Env| match text.chars().nth(sent) {
        Some(c) => {
            e.type_text(&c.to_string());
            sent += 1;
            Flow::Wait
        }
        None => {
            sent = 0;
            Flow::Next
        }
    })
}

fn expect(view: ViewMode, what: &'static str, name: &'static str) -> StepFn<State> {
    act(move |_, e: &mut Env| {
        let cursor = e.list_names().1.unwrap_or_else(|| "-".into());
        e.check(&format!("{view:?}: {what}"), cursor == name, cursor);
    })
}

fn view_steps(view: ViewMode) -> Vec<StepFn<State>> {
    vec![
        act(move |_, e| {
            e.run(Cmd::View(view));
            e.select(&["# Alt"]);
        }),
        frames(2),
        type_text("repos"),
        frames(1),
        expect(view, "\"repos\" jumps to repos", "repos"),
        sleep(PAUSE),
        type_text("z"),
        frames(1),
        expect(view, "after a pause \"z\" jumps to the last item", "zebra notes.txt"),
        sleep(PAUSE),
        type_text("r"),
        frames(1),
        expect(view, "\"r\" from the end wraps to Readme folder", "Readme folder"),
        type_text("r"),
        frames(1),
        expect(view, "\"rr\" cycles to Recordings", "Recordings"),
        type_text("r"),
        frames(1),
        expect(view, "\"rrr\" cycles to repos", "repos"),
        act(|_, e| e.key(egui::Key::Escape, egui::Modifiers::NONE)),
        frames(1),
        type_text("file 1"),
        frames(1),
        expect(view, "after Esc \"file 1\" (with a space) jumps to file 100", "file 100.txt"),
        sleep(PAUSE),
    ]
}

pub fn steps() -> Vec<StepFn<State>> {
    let mut steps = vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("typeahead");
            for name in FOLDERS {
                let _ = std::fs::create_dir_all(s.root.join(name));
            }
            for i in 0..300 {
                let _ = std::fs::write(s.root.join(format!("file {i:03}.txt")), "");
            }
            let _ = std::fs::write(s.root.join("zebra notes.txt"), "");
            e.sort_by_name();
            e.app.bench_open_tab(s.root.clone());
        }),
        loaded(),
    ];
    for view in [ViewMode::LargeIcons, ViewMode::Details, ViewMode::List] {
        steps.extend(view_steps(view));
    }
    steps.push(act(|s: &mut State, e| {
        e.run(Cmd::View(ViewMode::Details));
        fs_util::remove_tree(&s.root);
    }));
    steps
}
