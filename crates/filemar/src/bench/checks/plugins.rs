//! `FILEMAR_BENCH_ONLY=plugins`: plugin API 0.5 with the fault plugin (`bench/plugin_setup.rs` installs it). The
//! self-test writes one call at a time into the plugin's storage folder and runs its command `api`; the plugin makes
//! the call through the real host process and writes the answer back (`tests/fault-plugin/src/api.rs`). Checked
//! here: the selection modes (also `navigate` directly followed by `select`); [`super::plugins_tabs`]: tab actions
//! and `run_command`; [`super::plugins_ops`]: every `OP_*` on a temp folder, cancel, undo and redo;
//! [`super::plugins_ui`]: status bar progress, tinted rows, cell texts, the editable virtual folder (preselection,
//! Delete, the refresh, Ctrl+Z / redo) and the 100k benchmarks; [`super::plugins_vfs`]: API 0.9 with its fixture
//! (`tests/vfs-plugin`). Test files in `<temp>/filemar-plugintest`.

use super::super::check::{Env, Flow, StepFn, act, loaded, step, wait_until};
use super::super::plugin_setup::{FAULT_ID, failed};
use super::fs_util;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The fault plugin's command `api`.
const KEY: &str = "plugin.fault.api";
/// How long a call may take to answer (`select` on a loading list waits for the load).
const ANSWER_LIMIT: Duration = Duration::from_secs(20);

/// What the plugin answered to the last call.
#[derive(Default, Debug)]
pub struct Reply {
    pub ok: bool,
    /// The value (`ok`) or the error message.
    pub value: String,
    /// How long the call took in the plugin (µs).
    pub micros: u64,
    pub lines: Vec<String>,
}

impl Reply {
    fn parse(text: &str) -> Reply {
        let mut lines = text.lines();
        let mut first = lines.next().unwrap_or_default().split('\t');
        let ok = first.next() == Some("ok");
        let value = first.next().unwrap_or_default().to_owned();
        let micros = first.next().and_then(|m| m.parse().ok()).unwrap_or(0);
        Reply { ok, value, micros, lines: lines.map(str::to_owned).collect() }
    }

    /// For the log: `ok value` / `err message`.
    pub fn text(&self) -> String {
        format!("{} {}", if self.ok { "ok" } else { "err" }, self.value)
    }

    pub fn is(&self, value: &str) -> bool {
        self.ok && self.value == value
    }
}

#[derive(Default)]
pub struct State {
    pub root: PathBuf,
    /// The fault plugin's storage folder (where the calls go).
    pub storage: PathBuf,
    /// The plugin does not run: the remaining steps only pass by.
    pub off: bool,
    pub reply: Reply,
    /// The last file operation's result (`done`, `failed …`, `cancelled`; empty: none came).
    pub op: String,
    /// Tab ids and a group id found on the way.
    pub tab_a: u64,
    pub tab_b: u64,
    pub group: u64,
    /// The trash id of the trashed file.
    pub trash_id: String,
    /// The id of an operation whose end is checked later.
    pub pending: String,
    pub started: Option<std::time::Instant>,
    /// The fixture of API 0.9 does not run: its steps only pass by ([`super::plugins_vfs`]).
    pub vfs_off: bool,
    /// The fixture's storage folder.
    pub vfs_storage: PathBuf,
    /// What the worker of the stream checks found ([`super::plugins_vfs_stream`]).
    pub vfs_stream: super::plugins_vfs_stream::Report,
    /// What the worker of the checks of requests about files found ([`super::plugins_vfs_files`]).
    pub vfs_files: super::plugins_vfs_stream::Report,
    /// What the worker of the checks of requests about nodes found ([`super::plugins_vfs_look`]).
    pub vfs_look: super::plugins_vfs_stream::Report,
    /// What the worker of the throughput of copies found ([`super::plugins_vfs_xfer`]).
    pub vfs_xfer: super::plugins_vfs_stream::Report,
    /// Whether the preview pane was shown before the surface checks showed it ([`super::plugins_vfs_surface`]).
    pub surface_preview: bool,
    /// Where the canvas checks found block `a` before its transform moved ([`super::plugins_vfs_canvas`]).
    pub canvas_x: f32,
}

impl State {
    /// `<root>/a/<name>` as text.
    pub fn a(&self, name: &str) -> String {
        self.root.join("a").join(name).to_string_lossy().into_owned()
    }

    pub fn dir(&self, sub: &str) -> PathBuf {
        self.root.join(sub)
    }
}

/// `path` as text, for a call.
pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Sends the call `build` makes (fields) to the plugin.
pub fn send(build: impl Fn(&State) -> Vec<String> + 'static) -> StepFn<State> {
    act(move |s: &mut State, e: &mut Env| {
        if s.off {
            return;
        }
        let _ = std::fs::remove_file(s.storage.join("api-reply"));
        s.reply = Reply::default();
        let request = build(s).join("\t");
        if let Err(err) = std::fs::write(s.storage.join("api-request"), request) {
            e.note(format!("cannot write the call: {err}"));
            return;
        }
        e.root(|r, _, cx| r.run_plugin_command(KEY, None, cx));
    })
}

/// Waits for the plugin's answer to the last call.
pub fn answer() -> StepFn<State> {
    step(|s: &mut State, e: &mut Env| {
        if s.off {
            return Flow::Next;
        }
        match std::fs::read_to_string(s.storage.join("api-reply")) {
            Ok(text) => {
                s.reply = Reply::parse(&text);
                Flow::Next
            }
            Err(_) if e.wait_while(true, ANSWER_LIMIT) => Flow::Wait,
            Err(_) => {
                s.reply = Reply { value: "no answer".into(), ..Reply::default() };
                Flow::Next
            }
        }
    })
}

/// Waits for the end of the file operation the last call started (its id is the reply's value).
pub fn op_end() -> StepFn<State> {
    step(|s: &mut State, e: &mut Env| {
        s.op.clear();
        if s.off || !s.reply.ok {
            return Flow::Next;
        }
        let file = s.storage.join(format!("api-op-{}", s.reply.value));
        match std::fs::read_to_string(&file) {
            Ok(text) => {
                s.op = text.trim().to_owned();
                Flow::Next
            }
            Err(_) if e.wait_while(true, ANSWER_LIMIT) => Flow::Wait,
            Err(_) => Flow::Next,
        }
    })
}

/// A call and what to check afterwards (skipped while the plugin does not run).
pub fn call(
    v: &mut Vec<StepFn<State>>,
    build: impl Fn(&State) -> Vec<String> + 'static,
    then: impl FnMut(&mut State, &mut Env) + 'static,
) {
    v.push(send(build));
    v.push(answer());
    v.push(checked(then));
}

/// A file operation call: waits for its end before `then`.
pub fn op(
    v: &mut Vec<StepFn<State>>,
    build: impl Fn(&State) -> Vec<String> + 'static,
    then: impl FnMut(&mut State, &mut Env) + 'static,
) {
    v.push(send(build));
    v.push(answer());
    v.push(op_end());
    v.push(checked(then));
}

/// A step that does `f` unless the plugin is off.
pub fn checked(mut f: impl FnMut(&mut State, &mut Env) + 'static) -> StepFn<State> {
    act(move |s: &mut State, e: &mut Env| {
        if !s.off {
            f(s, e);
        }
    })
}

/// Waits until `done` holds (typed for this test's closures), up to `limit`.
pub fn until(limit: Duration, done: impl FnMut(&mut State, &mut Env) -> bool + 'static) -> StepFn<State> {
    wait_until(limit, done)
}

/// Fields from string slices.
pub fn fields(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

fn running(e: &Env) -> bool {
    let plugins = &e.shared().plugins;
    plugins.contributions.command(KEY).is_some()
        && plugins.plugin(FAULT_ID).is_some_and(|p| p.state == crate::plugins::State::Running)
}

/// The test files: `a/` with four files of different sizes and a folder `sub/` with two text files, `b/` empty.
fn setup(s: &mut State, e: &mut Env) {
    s.root = fs_util::fresh_root("plugintest");
    let a = s.dir("a");
    let _ = std::fs::create_dir_all(a.join("sub"));
    let _ = std::fs::create_dir_all(s.dir("b"));
    for (name, size) in [("alpha.txt", 10), ("beta.txt", 30), ("gamma.txt", 20), ("delta.md", 40)] {
        let _ = std::fs::write(a.join(name), "x".repeat(size));
    }
    let _ = std::fs::write(a.join("sub").join("x.txt"), "x");
    let _ = std::fs::write(a.join("sub").join("y.txt"), "y");
    s.storage = e.shared().plugins.data_dir(FAULT_ID);
    if let Some(why) = failed() {
        s.off = true;
        e.check("The fault plugin is installed", false, why);
    }
    e.sort_by_name();
}

/// The active list's selected names, sorted and joined (the list shows folders first).
pub fn selected(e: &Env) -> String {
    let mut names = e.list_names().2;
    names.sort();
    names.join(",")
}

pub fn steps() -> Vec<StepFn<State>> {
    let mut v = vec![
        act(setup),
        step(|s: &mut State, e: &mut Env| {
            let busy = !s.off && !running(e);
            if e.wait_while(busy, Duration::from_secs(30)) { Flow::Wait } else { Flow::Next }
        }),
        act(|s: &mut State, e: &mut Env| {
            if s.off {
                return;
            }
            let ok = running(e);
            let state = e.shared().plugins.plugin(FAULT_ID).map(|p| format!("{:?}", p.state)).unwrap_or_default();
            e.check("The fault plugin runs", ok, state);
            s.off = !ok;
            if ok {
                e.open_tab(s.dir("a"));
            }
        }),
        loaded(),
    ];
    selection(&mut v);
    super::plugins_tabs::steps(&mut v);
    super::plugins_ops::steps(&mut v);
    super::plugins_ui::steps(&mut v);
    super::plugins_viewer::steps(&mut v);
    super::plugins_vfs::steps(&mut v);
    v.push(act(|s: &mut State, _| fs_util::remove_tree(&s.root)));
    v
}

/// The selection modes on `a/` (alpha.txt, beta.txt, delta.md, gamma.txt, sub), the folder check, the focus and
/// `navigate` directly followed by `select`.
fn selection(v: &mut Vec<StepFn<State>>) {
    let sel = |mode: &'static str, what: &'static str, names: &'static [&'static str]| {
        move |s: &State| {
            let mut f = fields(&["select", mode, what, "-", "-"]);
            f.extend(names.iter().map(|n| s.a(n)));
            f
        }
    };
    let expect = |label: &'static str, matched: &'static str, names: &'static str| {
        move |s: &mut State, e: &mut Env| {
            let now = selected(e);
            let detail = format!("{}; selected {now}", s.reply.text());
            e.check(label, s.reply.is(matched) && now == names, detail);
        }
    };
    call(
        v,
        sel("replace", "paths", &["alpha.txt", "gamma.txt"]),
        expect("select: replace by paths", "2", "alpha.txt,gamma.txt"),
    );
    call(v, sel("add", "paths", &["delta.md"]), expect("select: add", "1", "alpha.txt,delta.md,gamma.txt"));
    call(v, sel("remove", "paths", &["alpha.txt"]), expect("select: remove", "1", "delta.md,gamma.txt"));
    call(v, sel("toggle", "paths", &["gamma.txt", "beta.txt"]), expect("select: toggle", "2", "beta.txt,delta.md"));
    call(
        v,
        |_| fields(&["select", "replace", "pattern", "-", "-", "*.txt"]),
        expect("select: pattern", "3", "alpha.txt,beta.txt,gamma.txt"),
    );
    call(v, sel("replace", "invert", &[]), expect("select: invert (matches every shown item)", "5", "delta.md,sub"));
    call(v, sel("replace", "none", &[]), expect("select: none", "0", ""));
    call(v, sel("replace", "all", &[]), expect("select: all", "5", "alpha.txt,beta.txt,delta.md,gamma.txt,sub"));
    call(
        v,
        |s| vec!["select".into(), "replace".into(), "paths".into(), text(&s.dir("b")), "-".into(), s.a("beta.txt")],
        |s, e| {
            let detail = format!("{}; selected {}", s.reply.text(), selected(e));
            e.check("select: refused when the list shows another folder", !s.reply.ok, detail);
        },
    );
    call(
        v,
        |s| {
            let (beta, gamma) = (s.a("beta.txt"), s.a("gamma.txt"));
            vec!["select".into(), "replace".into(), "paths".into(), text(&s.dir("a")), gamma.clone(), beta, gamma]
        },
        |s, e| {
            let cursor = e.list_names().1.unwrap_or_default();
            let detail = format!("{}; cursor {cursor}", s.reply.text());
            e.check("select: the focus item gets the cursor", s.reply.is("2") && cursor == "gamma.txt", detail);
        },
    );
    call(
        v,
        |s| {
            let sub = s.dir("a").join("sub");
            vec!["navigate-select".into(), text(&sub), text(&sub.join("y.txt"))]
        },
        |s, e| {
            let at = e.active_path() == s.dir("a").join("sub");
            let detail = format!("{}; at {}; selected {}", s.reply.text(), e.active_path().display(), selected(e));
            e.check(
                "navigate directly followed by select waits for the load",
                at && s.reply.is("1") && selected(e) == "y.txt",
                detail,
            );
        },
    );
    call(
        v,
        |_| fields(&["selection"]),
        |s, e| {
            let y = text(&s.dir("a").join("sub").join("y.txt"));
            let ok = s.reply.ok && s.reply.value == y && s.reply.lines == [y.clone()];
            e.check(
                "get_selection: the paths and the focused item",
                ok,
                format!("{} {:?}", s.reply.text(), s.reply.lines),
            );
            e.run(crate::commands::Cmd::ParentFolder);
        },
    );
    v.push(loaded());
}
