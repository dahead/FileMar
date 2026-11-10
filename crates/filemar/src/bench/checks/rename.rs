//! `FILEMAR_BENCH_ONLY=rename`: batch rename through the dialog – the preview of literal and regex replace, scopes,
//! counters, case changes and every kind of problem; renaming on disk and undo; swaps and case-only renames
//! (core `rename::execute`); the dialog for a screenshot. Test files in `<temp>/filemar-renametest`.

use super::super::check::{Env, StepFn, act, frames, loaded, wait_until};
use super::fs_util::{self, names};
use crate::commands::Cmd;
use filemar_core::rename::{self, CaseChange, RenameOptions, RenamePreview, RenameProblem, Scope};
use std::path::PathBuf;
use std::time::Duration;

const SELECTED: [&str; 3] = ["IMG_001.JPG", "IMG_002.JPG", "notes.txt"];

#[derive(Default)]
pub struct State {
    root: PathBuf,
}

/// "new | new !problem | …" of the dialog's preview for `options`.
fn preview(e: &mut Env, options: RenameOptions) -> (String, Vec<RenamePreview>) {
    let Some(dialog) = e.read(|r, _| r.bench_rename_dialog()) else { return ("no dialog".into(), Vec::new()) };
    let previews = dialog.update(e.cx, |d, cx| {
        d.options = options;
        cx.notify();
        d.bench_previews().to_vec()
    });
    let text = previews
        .iter()
        .map(|p| match p.problem {
            Some(problem) => format!("{} !{problem:?}", p.new),
            None => p.new.clone(),
        })
        .collect::<Vec<_>>()
        .join(" | ");
    (text, previews)
}

fn opts(f: impl FnOnce(&mut RenameOptions)) -> RenameOptions {
    let mut o = RenameOptions::default();
    f(&mut o);
    o
}

fn expect(e: &mut Env, what: &str, options: RenameOptions, expected: &str) {
    let (text, _) = preview(e, options);
    e.check(what, text == expected, text);
}

fn count_problems(e: &mut Env, what: &str, options: RenameOptions, problem: RenameProblem, n: usize) {
    let (text, previews) = preview(e, options);
    let found = previews.iter().filter(|p| p.problem == Some(problem)).count();
    e.check(what, found == n, text);
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("renametest");
            for name in SELECTED.iter().chain(&["other.txt"]) {
                let _ = std::fs::write(s.root.join(name), name);
            }
            e.sort_by_name();
            e.open_tab(s.root.clone());
        }),
        loaded(),
        act(|_, e| {
            e.select(&SELECTED);
            e.run(Cmd::Rename); // F2 itself, not Edit → Rename multiple
            let open = e.read(|r, _| r.bench_rename_dialog()).is_some();
            e.check("F2 with several items opens batch rename", open, format!("{:?}", e.list_names().2));
        }),
        frames(2),
        act(|_, e| {
            let literal = opts(|o| (o.search, o.replace) = ("IMG_".into(), "Holiday ".into()));
            expect(e, "Literal replace in the name", literal, "Holiday 001.JPG | Holiday 002.JPG | notes.txt");
            let regex = opts(|o| {
                (o.search, o.replace, o.use_regex) = (r"IMG_(\d+)".into(), "Photo-$1".into(), true);
            });
            expect(e, "Regex with a group", regex, "Photo-001.JPG | Photo-002.JPG | notes.txt");
            let dollar = opts(|o| (o.search, o.replace) = ("$".into(), "x".into()));
            expect(e, "A literal $ is no regex", dollar, "IMG_001.JPG | IMG_002.JPG | notes.txt");
            let ext = opts(|o| {
                (o.search, o.replace, o.scope) = ("jpg".into(), "jpeg".into(), Scope::ExtensionOnly);
            });
            expect(e, "Extension only (ignoring case)", ext, "IMG_001.jpeg | IMG_002.jpeg | notes.txt");
            let counter = opts(|o| (o.pattern, o.start, o.digits) = ("Trip {n}".into(), 7, 3));
            expect(e, "Pattern with a counter", counter, "Trip 007.JPG | Trip 008.JPG | Trip 009.txt");
            let lower = opts(|o| (o.case, o.scope) = (CaseChange::Lower, Scope::NameAndExtension));
            expect(e, "Lower case name and extension", lower, "img_001.jpg | img_002.jpg | notes.txt");
            let same = opts(|o| o.pattern = "same".into());
            count_problems(e, "The same new name twice is a conflict", same, RenameProblem::Duplicate, 2);
            let taken = opts(|o| (o.search, o.replace) = ("notes".into(), "other".into()));
            count_problems(e, "An existing item in the folder is a conflict", taken, RenameProblem::AlreadyExists, 1);
            let bad = opts(|o| (o.search, o.use_regex) = ("(".into(), true));
            count_problems(e, "An invalid regex is reported", bad, RenameProblem::InvalidRegex, 3);
            let chars = opts(|o| (o.search, o.replace) = ("notes".into(), "a/b".into()));
            count_problems(e, "Invalid characters are reported", chars, RenameProblem::InvalidCharacters, 1);
            // Rename on disk.
            let literal = opts(|o| (o.search, o.replace) = ("IMG_".into(), "Holiday ".into()));
            preview(e, literal);
            if let Some(dialog) = e.read(|r, _| r.bench_rename_dialog()) {
                dialog.update(e.cx, |d, cx| d.bench_start(cx));
            }
        }),
        wait_until(Duration::from_secs(5), |_, e| e.read(|r, _| r.bench_rename_dialog()).is_none()),
        loaded(),
        frames(2),
        act(|s: &mut State, e| {
            let disk = names(&s.root).join(",");
            let ok = disk == "Holiday 001.JPG,Holiday 002.JPG,notes.txt,other.txt";
            e.check("Rename: the new names on disk", ok, &disk);
            let shown = e.list_names().0.join(",");
            e.check("The list shows the new names", shown.contains("Holiday 001.JPG"), shown);
            e.run(Cmd::Undo);
        }),
        frames(10),
        loaded(),
        act(|s: &mut State, e| {
            let disk = names(&s.root).join(",");
            e.check("Undo restores every name", disk == "IMG_001.JPG,IMG_002.JPG,notes.txt,other.txt", disk);
            e.run(Cmd::Redo);
        }),
        frames(10),
        loaded(),
        act(|s: &mut State, e| {
            let disk = names(&s.root).join(",");
            e.check("Redo renames again", disk == "Holiday 001.JPG,Holiday 002.JPG,notes.txt,other.txt", disk);
            e.run(Cmd::Undo);
        }),
        frames(10),
        loaded(),
        act(|s: &mut State, e| {
            let disk = names(&s.root).join(",");
            e.check("Undo after redo restores every name", disk == "IMG_001.JPG,IMG_002.JPG,notes.txt,other.txt", disk);
            // Swap, case-only and folder rename in one go (the engine behind the dialog), then back.
            let dir = s.root.join("swap");
            let _ = std::fs::create_dir_all(dir.join("dir1"));
            for (name, text) in [("a.txt", "A"), ("b.txt", "B"), ("case.txt", "C")] {
                let _ = std::fs::write(dir.join(name), text);
            }
            let pairs: Vec<(String, String)> =
                [("a.txt", "b.txt"), ("b.txt", "a.txt"), ("case.txt", "CASE.txt"), ("dir1", "Dir2")]
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect();
            let case = e.shared().platform.path_case();
            let result = rename::execute(&dir, &pairs, case);
            let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_default();
            let listed = names(&dir);
            let ok = result.errors.is_empty()
                && result.done.len() == 4
                && read("a.txt") == "B"
                && read("b.txt") == "A"
                && listed.contains(&"CASE.txt".to_owned())
                && dir.join("Dir2").is_dir();
            e.check("Swap a <-> b, a case-only and a folder rename", ok, format!("{listed:?} {:?}", result.errors));
            let temp = listed.iter().any(|n| n.starts_with("~filemar-rename-"));
            e.check("No temporary names left", !temp, "");
            let back: Vec<(String, String)> = result.done.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
            let undone = rename::execute(&dir, &back, case);
            let listed = names(&dir);
            let ok = undone.errors.is_empty()
                && read("a.txt") == "A"
                && listed.contains(&"case.txt".to_owned())
                && dir.join("dir1").is_dir();
            e.check("Undo of the swap restores every name", ok, format!("{listed:?}"));
            // The dialog for a screenshot.
            e.select(&SELECTED);
            e.run(Cmd::RenameMultiple);
            let shot = opts(|o| {
                (o.search, o.replace, o.use_regex) = (r"(\w+)".into(), "File-$1".into(), true);
                (o.pattern, o.digits) = ("{n} {name}".into(), 2);
            });
            preview(e, shot);
        }),
        frames(4),
        act(|s: &mut State, e| {
            let open = e.read(|r, _| r.bench_rename_dialog()).is_some();
            e.check("The dialog opens again with a regex and a pattern", open, "");
            e.note_no_capture();
            e.root(|r, window, cx| r.bench_close_dialog(window, cx));
            fs_util::remove_tree(&s.root);
        }),
    ]
}
