//! `FILEMAR_BENCH_ONLY=sessions`: saved tab sessions – save the window's tabs (with group and active tab), add a
//! session to the window (its group gets a new id), replace the tabs (the old ones can be reopened), open it in a
//! new window, save the current tabs into it; a screenshot of the dialog.

use super::super::check::{Env, Flow, StepFn, act, frames, step};
use super::fs_util;
use super::groups::strip;
use crate::app::Request;
use crate::dialogs::tab_sessions::{OpenMode, SessionAction};
use std::path::PathBuf;
use std::time::Duration;

const NAME: &str = "Project X";
const BEFORE: &str = "Alpha,[Work]Beta,Gamma";

#[derive(Default)]
pub struct State {
    root: PathBuf,
    group: String,
    windows: usize,
}

fn grouped(e: &Env) -> usize {
    e.app.bench_tabs().tabs.iter().filter(|t| t.group.is_some()).count()
}

fn active_title(e: &Env) -> String {
    e.app.bench_tabs().active_tab().title().into_owned()
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("sessions");
            for name in ["Alpha", "Beta", "Gamma"] {
                let _ = std::fs::create_dir_all(s.root.join(name));
            }
            e.shared.settings.confirm_close_tabs = false; // never written in this mode
            e.shared.session.tab_sessions.clear();
            let tabs = e.app.bench_tabs_mut();
            let old: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
            for name in ["Alpha", "Beta", "Gamma"] {
                let end = tabs.tabs.len();
                tabs.open(s.root.join(name), Some(end), None, false);
            }
            tabs.close_many(&old);
            s.group = tabs.add_to_new_group(1).unwrap_or_default();
            tabs.add_to_group(2, &s.group.clone());
            tabs.rename_group(&s.group, "Work");
            tabs.activate(2);
        }),
        frames(2),
        act(|_, e| {
            e.app.bench_tab_session(SessionAction::Save(NAME.into()), e.shared);
            let saved = e.shared.session.tab_sessions.first();
            let ok = saved.is_some_and(|x| {
                let members = x
                    .groups
                    .first()
                    .map_or(0, |g| x.tabs.iter().filter(|t| t.group_id.as_ref() == Some(&g.id)).count());
                x.name == NAME
                    && x.tabs.len() == 3
                    && x.groups.len() == 1
                    && x.groups[0].name == "Work"
                    && members == 2
                    && x.active_tab == 2
            });
            e.check("Save: all tabs, the group and the active tab", ok, strip(e));
            e.app.bench_tab_session(SessionAction::Open(0, OpenMode::Add), e.shared);
        }),
        frames(2),
        act(|s: &mut State, e| {
            let tabs = e.app.bench_tabs();
            let groups = tabs.group_order();
            let ok = tabs.tabs.len() == 6
                && groups.len() == 2
                && groups[0] != groups[1]
                && groups.iter().all(|g| tabs.group(g).is_some_and(|g| g.name == "Work"))
                && tabs.active == 5
                && strip(e) == format!("{BEFORE},{BEFORE}");
            e.check(
                "Add to this window: 6 tabs, a second group with its own id, its active tab selected",
                ok,
                strip(e),
            );
            let unchanged = e.shared.session.tab_sessions[0].groups[0].id == s.group;
            e.check("The saved session keeps its group id", unchanged, "");
            let tabs = e.app.bench_tabs_mut();
            let extra: Vec<u64> = tabs.tabs.iter().skip(3).map(|t| t.id).collect();
            tabs.close_many(&extra);
            e.app.bench_tab_session(SessionAction::Open(0, OpenMode::Replace), e.shared);
        }),
        frames(2),
        act(|s: &mut State, e| {
            let (active, reopen) = (e.app.bench_tabs().active, e.app.bench_tabs().can_reopen());
            let ok = strip(e) == BEFORE && grouped(e) == 2 && active == 2 && active_title(e) == "Gamma";
            e.check("Replace the tabs of this window", ok, strip(e));
            e.check("The replaced tabs can be reopened", reopen, "");
            s.windows = e.shared.windows.len();
            e.app.bench_tab_session(SessionAction::Open(0, OpenMode::NewWindow), e.shared);
        }),
        step(|s: &mut State, e| {
            let waiting = e.shared.windows.len() <= s.windows;
            if e.wait_while(waiting, Duration::from_secs(5)) { Flow::Wait } else { Flow::Next }
        }),
        frames(3),
        act(|_, e| {
            let own = e.app.id.clone();
            let other = e.shared.windows.iter().find(|w| w.id != own).cloned();
            let ok =
                other.as_ref().is_some_and(|w| w.tabs == 3 && w.groups.iter().any(|g| g.name == "Work" && g.tabs == 2));
            e.check("Open in a new window: its tabs with the group", ok, format!("{other:?}"));
            if let Some(w) = other {
                e.shared.requests.push(Request::CloseWindow(w.id));
            }
        }),
        frames(3),
        act(|_, e| {
            let first = e.app.bench_tabs().tabs[0].id;
            e.app.bench_tabs_mut().close_many(&[first]);
            e.app.bench_tab_session(SessionAction::Update(0), e.shared);
            let saved = &e.shared.session.tab_sessions[0];
            e.check("Save the current tabs into the session", saved.tabs.len() == 2 && saved.name == NAME, "");
            let ctx = e.ctx.clone();
            e.app.bench_run(&ctx, crate::commands::Cmd::TabSessions, e.shared);
        }),
        frames(4),
        act(|_, e| {
            if !e.request_capture() {
                e.note("screenshots need the CPU renderer");
            }
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.save_capture("sessions-dialog");
            e.app.bench_close_dialog();
            e.app.bench_tab_session(SessionAction::Delete(0), e.shared);
            e.check("Delete the session", e.shared.session.tab_sessions.is_empty(), "");
            fs_util::remove_tree(&s.root);
        }),
    ]
}
