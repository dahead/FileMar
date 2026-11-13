//! `FILEMAR_BENCH_ONLY=reload`: what the list keeps while its folder changes – calculated folder sizes survive a
//! watcher change of the folder's entry and a reload, an inline rename survives a reload (as the watcher starts it
//! after many changes). Test folder `<temp>/filemar-reloadtest`.

use super::super::check::{Env, StepFn, act, frames, loaded, sleep, wait_until};
use super::fs_util;
use crate::commands::Cmd;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Bytes in `sub` when its size is calculated.
const SUB_BYTES: u64 = 1000;

#[derive(Default)]
pub struct State {
    root: PathBuf,
}

fn sub_size(e: &Env) -> Option<u64> {
    e.read(|r, cx| r.active_list().and_then(|l| l.read(cx).bench_folder_size("sub")))
}

/// Reads the folder again the way the watcher does after many changes (no command, the focus stays).
fn reload(e: &mut Env) {
    e.root(|r, _, cx| {
        if let Some(list) = r.active_list() {
            list.update(cx, |l, cx| l.refresh(cx));
        }
    });
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("reloadtest");
            let _ = fs::create_dir_all(s.root.join("sub"));
            let _ = fs::write(s.root.join("sub").join("a.bin"), vec![0u8; SUB_BYTES as usize]);
            for name in ["b.txt", "c.txt"] {
                let _ = fs::write(s.root.join(name), name);
            }
            e.sort_by_name();
            e.open_tab(s.root.clone());
        }),
        loaded(),
        act(|_, e| e.run(Cmd::CalculateFolderSizes)),
        wait_until(Duration::from_secs(10), |_, e| sub_size(e).is_some()),
        act(|s: &mut State, e| {
            let size = sub_size(e);
            e.check("Calculate folder sizes", size == Some(SUB_BYTES), format!("{size:?}"));
            // A write inside changes the folder's entry (its time): the watcher reports it.
            let sub = s.root.join("sub");
            let _ = fs::write(sub.join("b.bin"), "new");
            let _ = fs::File::open(&sub).and_then(|f| f.set_modified(SystemTime::now()));
        }),
        sleep(Duration::from_millis(1500)),
        act(|_, e| {
            let size = sub_size(e);
            e.check(
                "A calculated folder size stays when the folder changes",
                size == Some(SUB_BYTES),
                format!("{size:?}"),
            );
            reload(e);
        }),
        loaded(),
        act(|_, e| {
            let size = sub_size(e);
            e.check("A calculated folder size stays after a reload", size == Some(SUB_BYTES), format!("{size:?}"));
            e.select(&["c.txt"]);
            e.run(Cmd::Rename);
        }),
        frames(2),
        act(|s: &mut State, e| {
            let _ = fs::write(s.root.join("a.txt"), "new");
            reload(e);
        }),
        loaded(),
        act(|s: &mut State, e| {
            let target =
                e.read(|r, cx| r.active_list().and_then(|l| l.read(cx).bench_rename_target().map(str::to_owned)));
            e.check(
                "An inline rename stays on its item during a reload",
                target.as_deref() == Some("c.txt"),
                format!("{target:?}"),
            );
            e.key("escape");
            fs_util::remove_tree(&s.root);
        }),
    ]
}
