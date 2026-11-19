//! `FILEMAR_BENCH_ONLY=tags`: file tags – Ctrl+Alt+1 gives the selected file the first tag of the list (stored in the
//! file, read back by the list), Undo takes it off again, and the tag's view lists the file from the tag index.
//! Then `b.txt` gets the second tag, the list goes to that tag's view and back: the first view, shown from the folder
//! cache, gives its item its own path (it kept the second view's paths).
//! Test folder `<temp>/filemar-tagtest`; a file system without user attributes is noted and the test ends.

use super::super::check::{Env, StepFn, act, loaded, wait_until};
use super::fs_util;
use crate::commands::Cmd;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Default)]
pub struct State {
    root: PathBuf,
    /// The first tag of the list.
    tag: String,
    /// The second tag of the list (none: the back check is skipped).
    second: Option<String>,
    /// The folder cannot hold tags: the remaining steps only look.
    unsupported: bool,
}

fn stored(s: &State) -> Option<String> {
    filemar_platform::current().tags().read(&s.root.join("a.txt")).ok().flatten()
}

/// Whether the tag index lists `a.txt` with the tag (a short round trip to the index thread).
fn indexed(s: &State) -> bool {
    let file = s.root.join("a.txt");
    crate::tag_index::items_with(&s.tag).iter().any(|(path, _)| *path == file)
}

fn shown_mask(e: &Env, name: &str) -> u64 {
    e.read(|r, cx| r.active_list().map_or(0, |l| l.read(cx).bench_tag_mask(name)))
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("tagtest");
            for name in ["a.txt", "b.txt"] {
                let _ = fs::write(s.root.join(name), name);
            }
            let mut tags = e.shared().settings.tags.iter().flatten().map(|d| d.name.clone());
            s.tag = tags.next().unwrap_or_default();
            s.second = tags.next();
            let store = filemar_platform::current().tags();
            s.unsupported = store.write(&s.root.join("b.txt"), Some(&s.tag)).is_err();
            let _ = store.write(&s.root.join("b.txt"), None);
            if s.unsupported {
                e.note("The temporary folder cannot hold tags here: tag checks skipped");
            }
            e.sort_by_name();
            e.open_tab(s.root.clone());
        }),
        loaded(),
        act(|s: &mut State, e| {
            if !s.unsupported {
                e.select(&["a.txt"]);
                e.run(Cmd::ToggleTag(1));
            }
        }),
        wait_until(Duration::from_secs(5), |s: &mut State, e| s.unsupported || shown_mask(e, "a.txt") & 1 != 0),
        act(|s: &mut State, e| {
            if s.unsupported {
                return;
            }
            let value = stored(s);
            let ok = value.as_deref().is_some_and(|v| filemar_core::tags::has(v, &s.tag));
            e.check("Ctrl+Alt+1 stores the first tag in the file", ok, format!("{value:?}"));
            let mask = shown_mask(e, "a.txt");
            e.check("The list shows the tag", mask & 1 != 0, format!("{mask:#b}"));
            e.run(Cmd::Undo);
        }),
        wait_until(Duration::from_secs(5), |s: &mut State, _| s.unsupported || stored(s).is_none()),
        act(|s: &mut State, e| {
            if s.unsupported {
                return;
            }
            let value = stored(s);
            e.check("Undo takes the tag off the file again", value.is_none(), format!("{value:?}"));
            e.run(Cmd::Redo);
        }),
        // The file carries the tag as soon as the worker wrote it; the index hears of it once the window took the
        // worker's result: the view reads the index.
        wait_until(Duration::from_secs(5), |s: &mut State, _| s.unsupported || stored(s).is_some() && indexed(s)),
        act(|s: &mut State, e| {
            if !s.unsupported {
                e.open_tab(filemar_core::virtual_folder::tag_path(&s.tag));
            }
        }),
        loaded(),
        act(|s: &mut State, e| {
            if !s.unsupported {
                let (shown, ..) = e.list_names();
                let ok = shown.iter().any(|n| n == "a.txt") && !shown.iter().any(|n| n == "b.txt");
                e.check("The tag's view lists the tagged file from the index", ok, format!("{shown:?}"));
            }
            if let Some(second) = s.second.as_ref().filter(|_| !s.unsupported) {
                let b = s.root.join("b.txt");
                let _ = filemar_platform::current().tags().write(&b, Some(second));
                crate::tag_index::send_from_worker(crate::tag_index::Msg::Set(b, Some(second.clone())));
            }
        }),
        wait_until(Duration::from_secs(5), |s: &mut State, _| {
            let b = s.root.join("b.txt");
            let indexed = |tag: &str| crate::tag_index::items_with(tag).iter().any(|(path, _)| *path == b);
            s.unsupported || s.second.as_deref().is_none_or(indexed)
        }),
        act(|s: &mut State, e| {
            if let Some(second) = s.second.clone().filter(|_| !s.unsupported) {
                e.root(|r, _, cx| {
                    if let Some(list) = r.active_list() {
                        list.update(cx, |l, cx| l.navigate(filemar_core::virtual_folder::tag_path(&second), cx));
                    }
                });
            }
        }),
        loaded(),
        act(|s: &mut State, e| {
            if s.second.is_some() && !s.unsupported {
                e.run(Cmd::Back);
            }
        }),
        // No wait for the re-read: the cached view must be right before it ends.
        act(|s: &mut State, e| {
            if s.second.is_some() && !s.unsupported {
                let path = e.read(|r, cx| r.active_list().and_then(|l| l.read(cx).bench_item_path("a.txt")));
                let ok = path.as_deref() == Some(s.root.join("a.txt").as_path());
                e.check("Back to a cached tag view gives its items their own paths", ok, format!("{path:?}"));
            }
            for name in ["a.txt", "b.txt"] {
                let _ = filemar_platform::current().tags().write(&s.root.join(name), None);
            }
            fs_util::remove_tree(&s.root);
        }),
    ]
}
