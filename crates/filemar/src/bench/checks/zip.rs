//! `FILEMAR_BENCH_ONLY=zip`: ZIP folders through the window – compress the selection, browse inside the archive
//! (read-only, Up leaves it), a missing folder inside it, extract here twice ("(2)"), a real folder named
//! `backup.zip` (writable).
//! Zip slip and "never overwrite" are covered by the core tests (`archive::tests`). Test files in
//! `filemar-ziptest` in filemar's temporary folder.

use super::super::check::{Env, Flow, StepFn, act, frames, loaded, step};
use super::fs_util::{self, names};
use crate::commands::Cmd;
use crate::ops::Operations;
use filemar_core::archive::ArchiveIndex;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Default)]
pub struct State {
    root: PathBuf,
    /// Operations started before the last command, so `finished` knows when that command's one has ended.
    started: u64,
}

impl State {
    fn source(&self) -> PathBuf {
        self.root.join("source")
    }

    fn zip(&self) -> PathBuf {
        self.source().join("source.zip")
    }
}

/// Runs `cmd` and remembers how many operations were started before it.
fn run(s: &mut State, e: &mut Env, cmd: Cmd) {
    s.started = Operations::get(e.cx).started_count();
    e.run(cmd);
}

/// A step that waits until the operation the last command started has ended (in any UI language, unlike its
/// message).
fn finished() -> StepFn<State> {
    step(|s: &mut State, e: &mut Env| {
        let ops = Operations::get(e.cx);
        let done = ops.started_count() > s.started && ops.active_count() == 0;
        if e.wait_while(!done, Duration::from_secs(10)) { Flow::Wait } else { Flow::Next }
    })
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("ziptest");
            let src = s.source();
            let _ = std::fs::create_dir_all(src.join("docs").join("deep"));
            let _ = std::fs::create_dir_all(src.join("empty"));
            let _ = std::fs::write(src.join("readme.txt"), "hello");
            let _ = std::fs::write(src.join("docs").join("manual.md"), "# Manual");
            let _ = std::fs::write(src.join("docs").join("deep").join("data.json"), "{}");
            e.sort_by_name();
            e.open_tab(src);
        }),
        loaded(),
        act(|s: &mut State, e| {
            e.select(&["docs", "empty", "readme.txt"]);
            run(s, e, Cmd::CompressToZip);
        }),
        finished(),
        act(|s: &mut State, e| {
            let text = e.list_messages().0.unwrap_or_default();
            e.check("Compress several items: the ZIP is named after the folder", s.zip().is_file(), text);
            let entries = ArchiveIndex::open(&s.zip(), &|| false).map(|z| {
                let mut v: Vec<String> =
                    z.entries.iter().map(|x| if x.is_dir { format!("{}/", x.path) } else { x.path.clone() }).collect();
                v.sort();
                v.join(",")
            });
            let ok = entries
                .as_ref()
                .is_ok_and(|x| x == "docs/,docs/deep/,docs/deep/data.json,docs/manual.md,empty/,readme.txt");
            e.check("Compress: files, subfolders and the empty folder", ok, format!("{entries:?}"));
            e.open_tab(s.zip().join("docs"));
        }),
        loaded(),
        act(|_, e| {
            let shown = e.list_names().0.join(",");
            let read_only = e.read(|r, cx| r.active_list().is_some_and(|l| l.read(cx).is_read_only()));
            e.check("Browse a folder inside the ZIP (read-only)", shown == "deep,manual.md" && read_only, shown);
            e.run(Cmd::ParentFolder);
        }),
        loaded(),
        act(|s: &mut State, e| {
            let at_root = e.active_path() == s.zip();
            e.check("Up inside the ZIP: its root", at_root, e.active_path().display().to_string());
            e.run(Cmd::ParentFolder);
        }),
        loaded(),
        act(|s: &mut State, e| {
            let left = e.active_path() == s.source();
            e.check("Up from the ZIP's root: the folder holding it", left, e.active_path().display().to_string());
            e.open_tab(s.zip().join("missing"));
        }),
        loaded(),
        act(|s: &mut State, e| {
            let (_, error) = e.list_messages();
            e.check("A missing folder inside the ZIP is an error", error.is_some(), format!("{error:?}"));
            e.open_tab(s.source());
        }),
        loaded(),
        act(|s: &mut State, e| {
            e.select(&["source.zip"]);
            run(s, e, Cmd::ExtractHere);
        }),
        finished(),
        loaded(),
        act(|s: &mut State, e| {
            let out = s.source().join("source");
            let ok = out.join("empty").is_dir() && out.join("docs").join("manual.md").is_file();
            let text = e.list_messages().0.unwrap_or_default();
            e.check("Extract here: a new folder with everything", ok, text);
            e.select(&["source.zip"]);
            run(s, e, Cmd::ExtractHere);
        }),
        frames(2),
        finished(),
        act(|s: &mut State, e| {
            let listed = names(&s.source());
            let ok = listed.contains(&"source (2)".to_owned());
            e.check("Extract here again: \"source (2)\"", ok, format!("{listed:?}"));
            // A real folder named like an archive, opened directly (not seen in its parent's listing first).
            let _ = std::fs::create_dir_all(s.root.join("backup.zip").join("inner"));
            e.open_tab(s.root.join("backup.zip"));
        }),
        loaded(),
        act(|s: &mut State, e| {
            let shown = e.list_names().0.join(",");
            let read_only = e.read(|r, cx| r.active_list().is_some_and(|l| l.read(cx).is_read_only()));
            e.check("A real folder named backup.zip is a writable folder", shown == "inner" && !read_only, shown);
            fs_util::remove_tree(&s.root);
        }),
    ]
}
