//! The plugins self-test's part for 26.9 with the fixture's root `memxfer://`: a container that takes copies
//! offers Paste; real files and a folder copied into it arrive with their times; nodes copied and pasted into a
//! real folder are named by their labels made valid and dated by their times; a node of another root pasted into
//! it; a cut node moved out and deleted by its plugin; a shorter node continued after "Resume" on the card; and the
//! throughput of copies through filemar's file operations, both ways.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{events, go, names, until, vfs};
use super::plugins_vfs_stream::Line;
use crate::commands::Cmd;
use crate::ops::Operations;
use filemar_core::chain;
use filemar_core::file_ops::{self, FixedDecision, OpContext, OpKind, OpRequest, Progress, Resolution};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

const MIB: u64 = 1 << 20;
const SPEED: u64 = 256 * MIB;

fn at(ids: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "xfer", ids))
}

fn mem(ids: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "mem", ids))
}

/// The real folders of this part: what goes up, what comes down.
fn up(s: &State) -> PathBuf {
    s.root.join("xfer-up")
}

fn down(s: &State) -> PathBuf {
    s.root.join("xfer-down")
}

fn byte(i: u64) -> u8 {
    (i * 31 + i / 251) as u8
}

fn logged(s: &State, start: &str) -> bool {
    events(s).lines().any(|l| l.starts_with(start))
}

fn xfer_log(s: &State) -> String {
    events(s).lines().filter(|l| l.starts_with("xfer ")).collect::<Vec<_>>().join(" | ")
}

fn mtime(path: &Path) -> i64 {
    let modified = std::fs::metadata(path).and_then(|m| m.modified());
    modified.map(filemar_core::dir_reader::unix_secs).unwrap_or(0)
}

fn prepare(s: &State) -> std::io::Result<()> {
    let (up, down) = (up(s), down(s));
    std::fs::create_dir_all(up.join("sub"))?;
    std::fs::create_dir_all(&down)?;
    std::fs::write(up.join("up.txt"), "upload me")?;
    let dated = std::time::UNIX_EPOCH + Duration::from_secs(1_400_000_000);
    std::fs::File::options().write(true).open(up.join("up.txt"))?.set_modified(dated)?;
    std::fs::write(up.join("sub/deep.txt"), "deep")?;
    std::fs::write(up.join("part.bin"), (0..3 * MIB).map(byte).collect::<Vec<u8>>())
}

/// The last operation of the panel.
fn last_task<'a>(e: &'a mut Env<'_>) -> Option<&'a mut crate::ops::Task> {
    e.cx.global_mut::<Operations>().tasks.last_mut()
}

fn upload(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, e| {
        let ok = prepare(s);
        e.check("The files of the copies are made", ok.is_ok(), format!("{ok:?}"));
    }));
    go(v, at(&["docs"]));
    v.push(vfs(|s, e| {
        let on = e.read(|r, cx| r.command_enabled(Cmd::Paste, cx));
        e.check("A container that takes copies offers Paste", on, "");
        let sources = vec![up(s).join("up.txt"), up(s).join("sub")];
        let origin = e.own_id();
        crate::ops::start(OpKind::Copy, sources, Some(at(&["docs"])), &origin, e.cx);
    }));
    let arrived =
        |s: &State, e: &Env| logged(s, "xfer finished docs/sub/deep.txt 4") && names(e).contains(&"up.txt".into());
    v.push(until(Duration::from_secs(20), move |s, e| arrived(s, e)));
    v.push(vfs(move |s, e| {
        let ok = arrived(s, e)
            && logged(s, "xfer finished docs/up.txt 9 changed=1400000000")
            && logged(s, "xfer created docs/sub");
        e.check("Files and a folder copied into a container arrive with their times", ok, xfer_log(s));
    }));
}

fn download(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.select(&["a.txt", "x/y.txt"]);
        e.run(Cmd::Copy);
    }));
    v.push(vfs(|s, e| {
        let path = down(s);
        e.root(|r, _, cx| r.go(path, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| Path::new(&e.active_path()) == down(s) && e.list_loaded()));
    v.push(frames(2));
    v.push(vfs(|_, e| e.run(Cmd::Paste)));
    let done = |s: &State| down(s).join("a.txt").is_file() && down(s).join("x_y.txt").is_file();
    v.push(until(Duration::from_secs(20), move |s, _| done(s)));
    v.push(vfs(move |s, e| {
        let a = down(s).join("a.txt");
        let text = std::fs::read_to_string(&a).unwrap_or_default();
        let ok = done(s) && text == "alpha\n" && mtime(&a) == 1_600_000_000;
        e.check(
            "Nodes pasted into a real folder are named by their valid labels and keep their times",
            ok,
            format!("{text:?} {}", mtime(&a)),
        );
    }));
}

fn between_roots(v: &mut Vec<StepFn<State>>) {
    go(v, mem(&["data"]));
    v.push(vfs(|_, e| {
        e.select(&["small.txt"]);
        e.run(Cmd::Copy);
    }));
    go(v, at(&["docs"]));
    v.push(vfs(|_, e| e.run(Cmd::Paste)));
    v.push(until(Duration::from_secs(20), |s, _| logged(s, "xfer finished docs/small.txt 13")));
    v.push(vfs(|s, e| {
        e.check(
            "A node of another root pasted into a container is copied through the streams",
            logged(s, "xfer finished docs/small.txt 13"),
            xfer_log(s),
        );
    }));
    v.push(until(Duration::from_secs(10), |_, e| names(e).contains(&"small.txt".into())));
    v.push(vfs(|_, e| {
        e.select(&["up.txt"]);
        e.run(Cmd::Cut);
    }));
    v.push(vfs(|s, e| {
        let path = down(s);
        e.root(|r, _, cx| r.go(path, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| Path::new(&e.active_path()) == down(s) && e.list_loaded()));
    v.push(vfs(|_, e| e.run(Cmd::Paste)));
    let moved = |s: &State| down(s).join("up.txt").is_file() && logged(s, "xfer deleted docs/up.txt");
    v.push(until(Duration::from_secs(20), move |s, _| moved(s)));
    v.push(vfs(move |s, e| {
        let ok = moved(s) && mtime(&down(s).join("up.txt")) == 1_400_000_000;
        e.check("A cut node pasted into a real folder arrives and its plugin deletes it", ok, xfer_log(s));
    }));
}

fn resume(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, e| {
        let origin = e.own_id();
        crate::ops::start(OpKind::Copy, vec![up(s).join("part.bin")], Some(at(&["docs"])), &origin, e.cx);
    }));
    let waiting = |e: &mut Env| last_task(e).and_then(|t| t.conflict.as_ref()).map(|c| c.conflict.can_resume);
    v.push(until(Duration::from_secs(20), move |_, e| waiting(e).is_some()));
    v.push(vfs(move |_, e| {
        let offered = waiting(e);
        e.check("A shorter node that can be continued offers Resume", offered == Some(true), format!("{offered:?}"));
        if let Some(task) = last_task(e) {
            task.decide(Resolution::Resume);
        }
    }));
    let done = |s: &State| logged(s, "xfer finished docs/part.bin 3145728");
    v.push(until(Duration::from_secs(30), move |s, _| done(s)));
    v.push(vfs(move |s, e| {
        let ok = done(s) && logged(s, "xfer resumed docs/part.bin 1048576");
        e.check("Resume continues the node where it ends", ok, xfer_log(s));
    }));
}

/// 256 MiB through filemar's file operations: a real file into a node that drops the bytes, and the fixture's
/// `speed.bin` into a real file.
fn throughput(platform: &'static dyn filemar_platform::Platform, root: &Path) -> Vec<Line> {
    let mut lines = Vec::new();
    let big = root.join("xfer-speed.sink");
    let block: Vec<u8> = (0..MIB).map(byte).collect();
    let made = std::fs::File::create(&big).and_then(|mut f| {
        use std::io::Write as _;
        (0..SPEED / MIB).try_for_each(|_| f.write_all(&block))
    });
    if made.is_err() {
        lines.push(Line::Check("The file of the throughput is made", false, format!("{made:?}")));
        return lines;
    }
    let ctx = OpContext {
        case: platform.path_case(),
        trash: platform.trash(),
        files: platform.files(),
        conflicts: Arc::new(FixedDecision(Resolution::Replace)),
        nodes: Arc::new(crate::plugins::vfs::transfers::PluginNodes),
        names: platform.name_rules(),
    };
    let rate = |started: Instant| SPEED as f64 / MIB as f64 / started.elapsed().as_secs_f64().max(1e-6);
    let run = |sources: Vec<PathBuf>, target: PathBuf| {
        let request = OpRequest { kind: OpKind::Copy, sources, target: Some(target) };
        let started = Instant::now();
        let outcome = file_ops::run(&request, &ctx, &filemar_core::control::Control::new(), &Progress::default());
        (outcome.errors_text(), rate(started))
    };
    let (up_errors, up_rate) = run(vec![big.clone()], at(&[]));
    lines.push(Line::Check("256 MiB are copied into a node", up_errors.is_empty(), up_errors));
    let into = root.join("xfer-speed");
    let _ = std::fs::create_dir_all(&into);
    let (down_errors, down_rate) = run(vec![mem(&["data", "speed.bin"])], into.clone());
    let size = std::fs::metadata(into.join("speed.bin")).map(|m| m.len()).unwrap_or(0);
    lines.push(Line::Check("256 MiB are copied out of a node", down_errors.is_empty() && size == SPEED, down_errors));
    lines.push(Line::Note(format!(
        "copy through the file operations, 256 MiB: into a node {up_rate:.0} MiB/s, out of a node {down_rate:.0} MiB/s"
    )));
    let _ = std::fs::remove_file(&big);
    let _ = std::fs::remove_dir_all(&into);
    lines
}

fn speed(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, e| {
        let (report, root, platform) = (s.vfs_xfer.clone(), s.root.clone(), e.shared().platform);
        crate::dialogs::spawn_worker("copy throughput", move || {
            let lines = throughput(platform, &root);
            *report.lock().unwrap_or_else(PoisonError::into_inner) = Some(lines);
        });
    }));
    v.push(until(Duration::from_secs(300), |s, _| s.vfs_xfer.lock().unwrap_or_else(PoisonError::into_inner).is_some()));
    v.push(vfs(|s, e| {
        let lines = s.vfs_xfer.lock().unwrap_or_else(PoisonError::into_inner).take().unwrap_or_default();
        for line in lines {
            match line {
                Line::Check(name, ok, detail) => e.check(name, ok, detail),
                Line::Note(text) => e.note(text),
            }
        }
    }));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    upload(v);
    download(v);
    between_roots(v);
    resume(v);
    speed(v);
    v.push(vfs(|s, e| {
        let root = s.root.clone();
        e.root(|r, _, cx| r.go(root, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| Path::new(&e.active_path()) == s.root && e.list_loaded()));
}
