//! The plugins self-test's part for API 0.9 with its fixture (`crates/filemar-plugin-host/tests/vfs-plugin`, plugin
//! id `vfs`): 26.1's form – every kind of field drawn; the empty required field keeps the default button off with
//! the reason and Enter does not answer; the plugin's live check refuses a value and accepts the next; Enter then
//! answers with the values (the plugin writes them to `form-answer.txt` in its storage folder); Esc answers as
//! cancelled without values.

use super::super::check::{Env, StepFn, act, frames, wait_until};
use super::super::plugin_setup::{VFS_ID, vfs_failed};
use super::plugins::State;
use crate::dialogs::plugin_dialog::{BenchForm, PluginDialog};
use std::time::Duration;

/// The fixture's command `form`.
const FORM: &str = "plugin.vfs.form";
/// The file the fixture writes a form's answer to.
const ANSWER: &str = "form-answer.txt";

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
        e.type_text("files.example.org");
    }));
    v.push(until(Duration::from_secs(5), |_, e| problem(e).is_empty()));
    v.push(vfs(|_, e| {
        let problem = problem(e);
        e.check("The plugin's live check accepts the next value", problem.is_empty(), problem);
        e.key("enter");
    }));
    v.push(until(Duration::from_secs(5), |s, _| answer(s).is_some()));
    v.push(vfs(|s, e| {
        let got = answer(s).unwrap_or_default();
        let expected = "0\nhost=files.example.org\nport=22\nprotocol=sftp\nuser=\npassword=secret\nremember=true\n\
                        key=\nremote=/srv\noptions=\ntimeout=30";
        e.check("Enter answers a form with its values", got == expected, got.replace('\n', " | "));
        let closed = form(e).is_none();
        e.check("The form closes after its answer", closed, "");
    }));
    open_form(v);
    v.push(vfs(|_, e| e.key("escape")));
    v.push(until(Duration::from_secs(5), |s, _| answer(s).is_some()));
    v.push(vfs(|s, e| {
        let got = answer(s).unwrap_or_default();
        e.check("Esc answers a form as cancelled, without values", got == "none", got.replace('\n', " | "));
    }));
}
