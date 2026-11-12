//! `FILEMAR_BENCH_ONLY=shell`: every detected shell, below the list and as a shell tab – how long opening takes on
//! the UI thread, when the prompt appears, that a typed command runs (its output comes back) and the longest frame
//! meanwhile (starting a shell must never block the UI); then the shell is closed again.

use super::super::check::{Env, Flow, StepFn, act, frames, step};
use crate::commands::Cmd;
use crate::terminal::TermSession;
use filemar_core::terminal::shell::ShellFamily;
use gpui::Entity;
use std::time::{Duration, Instant};

/// Output of the probe command (the command line itself does not contain it).
const MARKER: &str = "filemar-42";

#[derive(Default)]
pub struct State {
    /// (shell id, name, family, as tab) still to try; the first one is running.
    combos: Vec<(String, String, ShellFamily, bool)>,
    t0: Option<Instant>,
    open_ms: f64,
    prompt_ms: f64,
    longest: f64,
    tabs_before: usize,
}

/// The session the test opened: the active one of the active tab.
fn session(e: &Env) -> Option<Entity<TermSession>> {
    e.tabs(|t| t.active_tab().terms.active_session().cloned())
}

/// Everything the terminal shows (history and screen).
fn screen_text(e: &Env) -> String {
    let Some(s) = session(e) else { return String::new() };
    let term = s.read(e.cx).term();
    let (first, end) = term.line_range();
    if end == first {
        return String::new();
    }
    term.text((first, 0), (end - 1, 4096))
}

fn probe_command(family: ShellFamily) -> Option<&'static str> {
    match family {
        ShellFamily::Posix | ShellFamily::Fish => Some("echo filemar-$((6*7))\r"),
        ShellFamily::PowerShell => Some("'filemar-' + 6*7\r"),
        ShellFamily::Cmd => Some("echo filemar-%OS:~0,0%42\r"),
        ShellFamily::Other => None,
    }
}

fn ms(t0: Option<Instant>) -> f64 {
    t0.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0)
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        step(|_, e| {
            let known = e.shared().shells.get().is_some();
            if e.wait_while(!known, Duration::from_secs(10)) { Flow::Wait } else { Flow::Next }
        }),
        act(|s: &mut State, e| {
            let shells = e.shared().shells.get().cloned().unwrap_or_default();
            let names: Vec<&str> = shells.iter().map(|s| s.name.as_str()).collect();
            e.check("Shells detected", !shells.is_empty(), names.join(", "));
            for sh in &shells {
                for as_tab in [false, true] {
                    s.combos.push((sh.id.clone(), sh.name.clone(), sh.family, as_tab));
                }
            }
        }),
        // One block per shell and placement (the last step goes back here while combinations are left).
        act(|s: &mut State, e| {
            let Some((id, _, _, as_tab)) = s.combos.first().cloned() else { return };
            s.tabs_before = e.tabs(|t| t.tabs.len());
            let t0 = Instant::now();
            e.root(|r, window, cx| r.bench_open_shell(&id, as_tab, window, cx));
            s.open_ms = ms(Some(t0));
            s.t0 = Some(t0);
            s.longest = 0.0;
        }),
        step(|s: &mut State, e| {
            if s.combos.is_empty() {
                return Flow::Next;
            }
            s.longest = s.longest.max(e.frame_ms);
            let prompt = !screen_text(e).trim().is_empty();
            if e.wait_while(!prompt, Duration::from_secs(8)) {
                return Flow::Wait;
            }
            s.prompt_ms = ms(s.t0);
            if let Some(cmd) = probe_command(s.combos[0].2)
                && let Some(session) = session(e)
            {
                session.update(e.cx, |s, _| s.write(cmd.as_bytes().to_vec()));
            }
            Flow::Next
        }),
        step(|s: &mut State, e| {
            let Some((_, name, family, as_tab)) = s.combos.first().cloned() else { return Flow::Next };
            s.longest = s.longest.max(e.frame_ms);
            let text = screen_text(e);
            let alive = session(e).is_some_and(|s| !s.read(e.cx).exited());
            let answered = alive && (probe_command(family).is_none() || text.contains(MARKER));
            if e.wait_while(!answered, Duration::from_secs(8)) {
                return Flow::Wait;
            }
            let place = if as_tab { "tab" } else { "below" };
            let what = format!(
                "{name} ({place}): open {:.1} ms on the UI thread, prompt after {:.0} ms, command answered after {:.0} ms, longest frame {:.1} ms",
                s.open_ms,
                s.prompt_ms,
                ms(s.t0),
                s.longest
            );
            let last = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_owned();
            e.check(&what, answered && s.open_ms < 50.0, last);
            if as_tab {
                let shells = e.tabs(|t| t.active_tab().terms.shell_tab);
                e.check(&format!("{name}: opens as a shell tab"), shells, "");
            }
            e.run(Cmd::CloseShell);
            Flow::Next
        }),
        frames(2),
        step(|s: &mut State, e| {
            let Some((_, name, _, as_tab)) = s.combos.first().cloned() else { return Flow::Next };
            let (count, empty) = e.tabs(|t| (t.tabs.len(), t.active_tab().terms.sessions.is_empty()));
            let closed = count == s.tabs_before && empty;
            let place = if as_tab { "tab" } else { "below" };
            e.check(&format!("{name} ({place}): closed again"), closed, format!("{count} tabs"));
            s.combos.remove(0);
            if s.combos.is_empty() { Flow::Next } else { Flow::Back(4) }
        }),
    ]
}
