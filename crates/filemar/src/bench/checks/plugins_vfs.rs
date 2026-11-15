//! The plugins self-test's part for API 0.9 with its fixture (`crates/filemar-plugin-host/tests/vfs-plugin`, plugin
//! id `vfs`): 26.1's form – every kind of field drawn; the empty required field keeps the default button off with
//! the reason and Enter does not answer; the plugin's live check refuses a value and accepts the next; the form
//! stays open after OK, busy, then shows the plugin's error with the input kept; sent again, the plugin writes the
//! values to `form-answer.txt` in its storage folder and closes it; Esc answers as cancelled without values; a
//! secret stored, read back and removed in the real credential store. The listing of 26.2 / 26.3, the streams of
//! 26.4, the requests about real files of 26.5 and the calls of 26.6 follow in their own files.

use super::super::check::{Env, StepFn, act, frames, wait_until};
use super::super::plugin_setup::{FAULT_ID, VFS_ID, vfs_failed};
use super::plugins::State;
use crate::dialogs::plugin_dialog::{BenchForm, PluginDialog};
use std::time::Duration;

/// The fixture's command `form`.
const FORM: &str = "plugin.vfs.form";
/// The file the fixture writes a form's answer to.
const ANSWER: &str = "form-answer.txt";
/// The fixture's command `secret` and the file it writes the outcome to.
const SECRET: &str = "plugin.vfs.secret";
const SECRET_RESULT: &str = "secret-result.txt";

fn running(e: &Env) -> bool {
    let plugins = &e.shared().plugins;
    plugins.contributions.command(FORM).is_some()
        && plugins.plugin(VFS_ID).is_some_and(|p| p.state == crate::plugins::State::Running)
}

/// A step that does `f` unless the fixture is off.
fn vfs(mut f: impl FnMut(&mut State, &mut Env) + 'static) -> StepFn<State> {
    act(move |s: &mut State, e: &mut Env| {
        if !s.vfs_off {
            f(s, e);
        }
    })
}

fn until(limit: Duration, mut done: impl FnMut(&mut State, &mut Env) -> bool + 'static) -> StepFn<State> {
    wait_until(limit, move |s: &mut State, e: &mut Env| s.vfs_off || done(s, e))
}

/// The form a plugin shows: its number of fields, its values and why its default button is off.
fn form(e: &Env) -> Option<BenchForm> {
    e.read(|r, cx| r.bench_dialog_as::<PluginDialog>().and_then(|d| d.read(cx).bench_form(cx)))
}

/// The open form's state: `busy: …`, `error: …` or empty.
fn state(e: &Env) -> String {
    form(e).map(|f| f.state).unwrap_or_default()
}

/// The value of field `id` of the open form.
fn value(e: &Env, id: &str) -> String {
    form(e).and_then(|f| f.values.into_iter().find(|(f, _)| f == id)).map(|(_, v)| v.to_string()).unwrap_or_default()
}

/// Why the open form's default button is off (empty: it is on, or no form is open).
fn problem(e: &Env) -> String {
    form(e).and_then(|f| f.problem).unwrap_or_default()
}

fn answer(s: &State) -> Option<String> {
    std::fs::read_to_string(s.vfs_storage.join(ANSWER)).ok()
}

/// Runs the fixture's form command (after removing the last answer) and waits for the form.
fn open_form(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, e| {
        let _ = std::fs::remove_file(s.vfs_storage.join(ANSWER));
        e.root(|r, _, cx| r.run_plugin_command(FORM, None, cx));
    }));
    v.push(until(Duration::from_secs(5), |_, e| form(e).is_some()));
    v.push(frames(2));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    v.push(wait_until(Duration::from_secs(30), |_, e: &mut Env| vfs_failed().is_some() || running(e)));
    v.push(act(|s: &mut State, e: &mut Env| {
        let ok = running(e);
        let why = vfs_failed().map_or_else(
            || e.shared().plugins.plugin(VFS_ID).map(|p| format!("{:?}", p.state)).unwrap_or_default(),
            str::to_owned,
        );
        e.check("The fixture of API 0.9 runs", ok, why);
        s.vfs_off = !ok;
        s.vfs_storage = e.shared().plugins.data_dir(VFS_ID);
    }));
    checked_form(v);
    cancelled(v);
    secrets(v);
    super::plugins_vfs_list::steps(v);
    super::plugins_vfs_stream::steps(v);
    super::plugins_vfs_files::steps(v);
    super::plugins_vfs_recut::steps(v);
    super::plugins_vfs_look::steps(v);
    super::plugins_vfs_ops::steps(v);
    super::plugins_vfs_xfer::steps(v);
    super::plugins_vfs_open::steps(v);
    super::plugins_vfs_level::steps(v);
    super::plugins_vfs_surface::steps(v);
    super::plugins_vfs_canvas::steps(v);
    own_process(v);
}

/// 26.14, last of the group: the fixture runs in a host process of its own (`bench/plugin_setup.rs`), so when the
/// fault plugin crashes the shared one, filemar asks about the fault plugin only and the fixture answers on without
/// loading again.
fn own_process(v: &mut Vec<StepFn<State>>) {
    use crate::plugins::State as Run;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    const CRASH: &str = "plugin.fault.crash";
    let left = Arc::new(AtomicBool::new(false));
    let skip = |s: &State| s.off || s.vfs_off;
    let state = |e: &Env, id: &str| e.shared().plugins.plugin(id).map(|p| p.state.clone());
    v.push(act(move |s: &mut State, e: &mut Env| {
        if skip(s) {
            return;
        }
        let process = e.shared().plugins.plugin(VFS_ID).and_then(|p| p.manifest.as_ref().ok()).map(|m| m.process);
        let own = process == Some(filemar_plugin_host::manifest::Process::Own);
        e.check("The fixture of API 0.9 runs in a host process of its own", own, format!("{process:?}"));
        e.root(|r, _, cx| r.run_plugin_command(CRASH, None, cx));
    }));
    let seen = left.clone();
    v.push(wait_until(Duration::from_secs(20), move |s: &mut State, e: &mut Env| {
        if state(e, VFS_ID) != Some(Run::Running) {
            seen.store(true, Ordering::Relaxed);
        }
        skip(s) || (matches!(state(e, FAULT_ID), Some(Run::Off(_))) && e.read(|r, _| r.has_dialog()))
    }));
    v.push(frames(2));
    v.push(act(move |s: &mut State, e: &mut Env| {
        if skip(s) {
            return;
        }
        let fault = state(e, FAULT_ID);
        let ok = fault == Some(Run::Off(filemar_core::settings::PluginOff::Crashed)) && e.read(|r, _| r.has_dialog());
        e.check("A plugin that crashed the shared host process is turned off and named", ok, format!("{fault:?}"));
        let vfs = state(e, VFS_ID);
        let ok = vfs == Some(Run::Running) && running(e) && !left.load(Ordering::Relaxed);
        e.check("The plugin in a process of its own runs on without loading again", ok, format!("{vfs:?}"));
        // "Keep it off".
        e.key("escape");
    }));
    v.push(until(Duration::from_secs(5), |_, e| !e.read(|r, _| r.has_dialog())));
    open_form(v);
    v.push(vfs(|_, e| {
        e.check("It still answers: its form opens", form(e).is_some(), String::new());
        e.key("escape");
    }));
    v.push(until(Duration::from_secs(5), |_, e| form(e).is_none()));
}

/// Stored secrets: the fixture stores, reads back and removes one through the real credential store. A session
/// without one (the headless sway has no keyring) is noted, not checked.
fn secrets(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, e| {
        let _ = std::fs::remove_file(s.vfs_storage.join(SECRET_RESULT));
        e.root(|r, _, cx| r.run_plugin_command(SECRET, None, cx));
    }));
    v.push(until(Duration::from_secs(30), |s, _| s.vfs_storage.join(SECRET_RESULT).is_file()));
    v.push(vfs(|s, e| {
        let got = std::fs::read_to_string(s.vfs_storage.join(SECRET_RESULT)).unwrap_or_default();
        if got == "unsupported" {
            e.note("stored secrets: no credential store in this session, not checked");
        } else {
            e.check("A plugin stores a secret, reads it back and removes it", got == "ok", got);
        }
    }));
}

/// The form: every field drawn, the empty required field, the plugin's live check.
fn checked_form(v: &mut Vec<StepFn<State>>) {
    open_form(v);
    v.push(vfs(|_, e| {
        let fields = form(e).map(|f| (f.fields, f.values.len()));
        e.check("A plugin's form shows every field", fields == Some((13, 10)), format!("{fields:?}"));
        e.key("enter");
    }));
    v.push(frames(2));
    v.push(vfs(|s, e| {
        let problem = form(e).and_then(|f| f.problem);
        let open = form(e).is_some() && answer(s).is_none();
        let ok = open && problem.as_deref().is_some_and(|p| p.starts_with("Server"));
        e.check("An empty required field keeps the default button off, with the reason", ok, format!("{problem:?}"));
        e.type_text("bad.example.org");
    }));
    v.push(until(Duration::from_secs(5), |_, e| problem(e).contains("not allowed")));
    v.push(vfs(|_, e| {
        let problem = problem(e);
        e.check("The plugin's live check refuses a value", problem.contains("not allowed"), problem);
        e.key("ctrl-a");
        e.type_text("refused.example.org");
    }));
    v.push(until(Duration::from_secs(5), |_, e| problem(e).is_empty()));
    v.push(vfs(|_, e| {
        let problem = problem(e);
        e.check("The plugin's live check accepts the next value", problem.is_empty(), problem);
        e.key("enter");
    }));
    kept_open(v);
}

/// The form stays open after OK: busy at once, the plugin's "Connecting …" and its error with the input kept; sent
/// again, the plugin closes it.
fn kept_open(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        let state = state(e);
        e.check("A form kept open is busy after OK", state.starts_with("busy"), state);
    }));
    v.push(until(Duration::from_secs(5), |_, e| state(e).starts_with("error")));
    v.push(vfs(|s, e| {
        let (state, host) = (state(e), value(e, "host"));
        let ok = state == "error: Connection refused." && host == "refused.example.org" && answer(s).is_none();
        e.check("The plugin's error shows and the input is kept", ok, format!("{state}; {host}"));
        e.key("ctrl-a");
        e.type_text("files.example.org");
    }));
    v.push(until(Duration::from_secs(5), |_, e| state(e).is_empty() && problem(e).is_empty()));
    v.push(vfs(|_, e| e.key("enter")));
    v.push(until(Duration::from_secs(5), |s, e| answer(s).is_some() && form(e).is_none()));
    v.push(vfs(|s, e| {
        let got = answer(s).unwrap_or_default();
        let expected = "0\nhost=files.example.org\nport=22\nprotocol=sftp\nuser=\npassword=secret\nremember=true\n\
                        key=\nremote=/srv\noptions=\ntimeout=30";
        e.check("Enter answers a form with its values", got == expected, got.replace('\n', " | "));
        e.check("The plugin closes a form kept open", form(e).is_none(), "");
    }));
}

/// Esc closes a form and answers it as cancelled.
fn cancelled(v: &mut Vec<StepFn<State>>) {
    open_form(v);
    v.push(vfs(|_, e| e.key("escape")));
    v.push(until(Duration::from_secs(5), |s, _| answer(s).is_some()));
    v.push(vfs(|s, e| {
        let got = answer(s).unwrap_or_default();
        e.check("Esc answers a form as cancelled, without values", got == "none", got.replace('\n', " | "));
    }));
}
