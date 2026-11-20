//! `FILEMAR_BENCH_ONLY=comparefiles`: "Compare files" – three selected files (two equal) become one job whose result
//! has one duplicate group; "Details…" shows it as a tab, checksums are computed there (a second computation started
//! at once wins, none of the first one's values stay), and a folder opened in that tab and Back bring the result and
//! its checksums back from the folder cache. Without a selection the shown folder is searched with its subfolders,
//! the result lists only the duplicates, "Select duplicates" keeps the oldest or the newest of a group, "Replace with
//! hard links" makes the twins one file (the group leaves the view) and undo brings the duplicate back, and after
//! Delete of one twin its group, left with one file, leaves the result. Test
//! folder `<temp>/filemar-comparetest`.

use super::super::check::{Env, StepFn, act, loaded, wait_until};
use super::fs_util;
use crate::commands::Cmd;
use crate::ops::Operations;
use filemar_core::compare_files::Keep;
use filemar_core::hash::HashAlgorithm;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Default)]
pub struct State {
    root: PathBuf,
    /// The jobs there were before the comparison (its job is a newer one).
    before: u64,
    /// The comparison's job.
    job: u64,
}

/// The newest comparison job with a result, newer than `before`: (its id, its duplicate groups' sizes).
fn compared(e: &Env, before: u64) -> Option<(u64, Vec<usize>)> {
    e.read(|_, cx| {
        let ops = Operations::get(cx);
        let task = ops.tasks.iter().filter(|t| t.id > before).find(|t| t.compare_result().is_some())?;
        let groups = task.compare_result()?.groups.iter().map(|g| g.files.len()).collect();
        Some((task.id, groups))
    })
}

/// The shown compare view's text (with its checksums), and whether checksums are still computed.
fn view(e: &Env) -> (Option<String>, bool) {
    e.read(|r, cx| {
        let Some(list) = r.active_list() else { return (None, false) };
        let list = list.read(cx);
        (list.compare_text(), list.checksum_progress().is_some())
    })
}

fn checksums(e: &mut Env, algorithm: HashAlgorithm) {
    e.root(|r, _, cx| {
        if let Some(list) = r.active_list() {
            list.update(cx, |l, cx| l.compute_checksums(algorithm, cx));
        }
    });
}

/// How many lines of `text` carry a checksum of `algorithm`.
fn count(text: &str, algorithm: HashAlgorithm) -> usize {
    let mark = format!("  {} ", algorithm.name());
    text.lines().filter(|l| l.contains(&mark)).count()
}

/// Whether the two twins of the folder search are one file (`None`: unknown).
fn twins_linked(s: &State) -> Option<bool> {
    let files = filemar_platform::current().files();
    let dup = s.root.join("dup");
    Some(files.identity(&dup.join("x.bin"))? == files.identity(&dup.join("deep/y.bin"))?)
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("comparetest");
            for (name, text) in [("a.txt", "same"), ("b.txt", "same"), ("c.txt", "other")] {
                let _ = fs::write(s.root.join(name), text);
            }
            s.before = e.read(|_, cx| Operations::get(cx).tasks.iter().map(|t| t.id).max().unwrap_or(0));
            e.sort_by_name();
            e.open_tab(s.root.clone());
        }),
        loaded(),
        act(|_: &mut State, e| {
            e.select(&["a.txt", "b.txt", "c.txt"]);
            e.run(Cmd::CompareFiles);
        }),
        wait_until(Duration::from_secs(10), |s: &mut State, e| compared(e, s.before).is_some()),
        act(|s: &mut State, e| {
            let found = compared(e, s.before);
            let ok = found.as_ref().is_some_and(|(_, groups)| groups == &[2]);
            e.check("Three files, two equal: one duplicate group of two", ok, format!("{found:?}"));
            s.job = found.map_or(0, |(id, _)| id);
            e.open_tab(filemar_core::virtual_folder::compare_path(s.job));
        }),
        loaded(),
        act(|_: &mut State, e| {
            let (shown, ..) = e.list_names();
            e.check("The result tab lists the compared files", shown.len() == 3, format!("{shown:?}"));
            // The second computation replaces the first at once: none of the first one's values may arrive.
            checksums(e, HashAlgorithm::Sha256);
            checksums(e, HashAlgorithm::Md5);
        }),
        wait_until(Duration::from_secs(10), |_: &mut State, e| !view(e).1),
        act(|s: &mut State, e| {
            let text = view(e).0.unwrap_or_default();
            let (md5, sha) = (count(&text, HashAlgorithm::Md5), count(&text, HashAlgorithm::Sha256));
            e.check("The newer checksum computation wins", md5 == 3 && sha == 0, format!("MD5 {md5}, SHA-256 {sha}"));
            let root = s.root.clone();
            e.root(|r, _, cx| {
                if let Some(list) = r.active_list() {
                    list.update(cx, |l, cx| l.navigate(root, cx));
                }
            });
        }),
        loaded(),
        act(|_: &mut State, e| {
            let (text, _) = view(e);
            e.check("A list that left the compare view shows no result", text.is_none(), format!("{text:?}"));
            e.run(Cmd::Back);
        }),
        loaded(),
        act(|s: &mut State, e| {
            let text = view(e).0.unwrap_or_default();
            let md5 = count(&text, HashAlgorithm::Md5);
            e.check("Back shows the result with its checksums again", md5 == 3, format!("MD5 {md5}"));
            // A folder search: nothing selected, the shown folder with everything below it.
            let dup = s.root.join("dup");
            for (path, text) in [("x.bin", "twins"), ("deep/y.bin", "twins"), ("z.bin", "alone"), ("empty", "")] {
                let path = dup.join(path);
                let _ = fs::create_dir_all(path.parent().unwrap_or(&dup));
                let _ = fs::write(path, text);
            }
            // y.bin is the older twin.
            let old = std::time::SystemTime::now() - Duration::from_secs(86_400);
            let _ = fs::File::options().write(true).open(dup.join("deep/y.bin")).and_then(|f| f.set_modified(old));
            s.before = s.job;
            e.open_tab(dup);
        }),
        loaded(),
        act(|_: &mut State, e| {
            e.select(&[]);
            e.run(Cmd::CompareFiles);
        }),
        wait_until(Duration::from_secs(10), |s: &mut State, e| compared(e, s.before).is_some()),
        act(|s: &mut State, e| {
            let found = compared(e, s.before);
            let ok = found.as_ref().is_some_and(|(_, groups)| groups == &[2]);
            e.check("The shown folder is searched with its subfolders", ok, format!("{found:?}"));
            s.job = found.map_or(0, |(id, _)| id);
            e.open_tab(filemar_core::virtual_folder::compare_path(s.job));
        }),
        loaded(),
        act(|_: &mut State, e| {
            let (shown, ..) = e.list_names();
            e.check("A folder search lists only the duplicates", shown.len() == 2, format!("{shown:?}"));
            e.run(Cmd::SelectDuplicates(Keep::Oldest));
            let (_, _, selected) = e.list_names();
            e.check(
                "Select duplicates, keep the oldest: the newer twin",
                selected == ["x.bin"],
                format!("{selected:?}"),
            );
            e.run(Cmd::SelectDuplicates(Keep::Newest));
            let (_, _, selected) = e.list_names();
            e.check(
                "Select duplicates, keep the newest: the older twin",
                selected == ["y.bin"],
                format!("{selected:?}"),
            );
            e.run(Cmd::ReplaceWithHardLinks);
        }),
        // The view is read again after the job: one file under two names is no duplicate.
        wait_until(Duration::from_secs(10), |_: &mut State, e| e.list_names().0.is_empty()),
        act(|s: &mut State, e| {
            let same = twins_linked(s);
            e.check("Replace with hard links: the twins are one file", same == Some(true), format!("{same:?}"));
            let (shown, ..) = e.list_names();
            e.check("The linked twins leave the compare view", shown.is_empty(), format!("{shown:?}"));
            e.run(Cmd::Undo);
        }),
        wait_until(Duration::from_secs(10), |_: &mut State, e| e.list_names().0.len() == 2),
        act(|s: &mut State, e| {
            let same = twins_linked(s);
            e.check("Undo brings the duplicate back as a file of its own", same == Some(false), format!("{same:?}"));
            let (shown, ..) = e.list_names();
            e.check("After undo the twins are back in the compare view", shown.len() == 2, format!("{shown:?}"));
        }),
        act(|_: &mut State, e| {
            e.select(&["y.bin"]);
            e.run(Cmd::Delete);
        }),
        wait_until(Duration::from_secs(10), |_: &mut State, e| e.list_names().0.is_empty()),
        act(|s: &mut State, e| {
            let (shown, ..) = e.list_names();
            let gone = !s.root.join("dup/deep/y.bin").exists();
            let ok = shown.is_empty() && gone;
            e.check("Delete in a compare view: the group left with one file leaves it", ok, format!("{shown:?}"));
            fs_util::remove_tree(&s.root);
        }),
    ]
}
