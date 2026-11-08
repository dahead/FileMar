//! `FILEMAR_BENCH_ONLY=sessions`: saved tab sessions – save the window's tabs (with group and active tab), add a
//! session to the window (its group gets a new id), replace the tabs (the old ones can be reopened), open it in a
//! new window, save the current tabs into it; the dialog opens.

use super::super::check::{Env, StepFn, act, frames, wait_until};
use super::fs_util;
use super::groups::{replace_tabs, strip};
use crate::dialogs::tab_sessions::{OpenMode, SessionAction};
use filemar_core::listing::sort::{SortKey, SortOrder};
use filemar_core::settings::ViewMode;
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
    e.tabs(|t| t.tabs.iter().filter(|t| t.group.is_some()).count())
}

fn active_title(e: &Env) -> String {
    e.tabs(|t| t.active_tab().folder_title().into_owned())
}

fn session(e: &mut Env, action: SessionAction) {
    e.root(|r, window, cx| r.bench_tab_session(action, window, cx));
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("sessions");
            for name in ["Alpha", "Beta", "Gamma"] {
                let _ = std::fs::create_dir_all(s.root.join(name));
            }
            e.shared_mut(|s| {
                s.settings.confirm_close_tabs = false; // never written in this mode
                s.session.tab_sessions.clear();
            });
            replace_tabs(e, &s.root, &["Alpha", "Beta", "Gamma"]);
            s.group = e.tabs_mut(|tabs| {
                let group = tabs.add_to_new_group(1).unwrap_or_default();
                tabs.add_to_group(2, &group);
                tabs.rename_group(&group, "Work");
                tabs.activate(2);
                group
            });
        }),
        frames(2),
        act(|_, e| {
            // The active tab's own sort order and view are saved with it.
            let by_size = SortOrder { key: SortKey::Size, descending: true };
            e.root(|r, _, cx| {
                if let Some(list) = r.active_list() {
                    list.update(cx, |l, cx| {
                        l.set_sort(by_size, cx);
                        l.restore_view(ViewMode::Tiles, cx);
                    });
                }
            });
            session(e, SessionAction::Save(NAME.into()));
            let saved = e.shared().session.tab_sessions.first().and_then(|x| x.tabs.get(2).cloned());
            let kept = saved.as_ref().is_some_and(|t| t.sort == Some(by_size) && t.view == Some(ViewMode::Tiles));
            e.check("Save: the tab's sort order and view", kept, format!("{:?}", saved.map(|t| (t.sort, t.view))));
            let ok = e.shared().session.tab_sessions.first().is_some_and(|x| {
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
            session(e, SessionAction::Open(0, OpenMode::Add));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let shape = e.tabs(|tabs| {
                let groups = tabs.group_order();
                tabs.tabs.len() == 6
                    && groups.len() == 2
                    && groups[0] != groups[1]
                    && groups.iter().all(|g| tabs.group(g).is_some_and(|g| g.name == "Work"))
                    && tabs.active == 5
            });
            let ok = shape && strip(e) == format!("{BEFORE},{BEFORE}");
            e.check(
                "Add to this window: 6 tabs, a second group with its own id, its active tab selected",
                ok,
                strip(e),
            );
            let unchanged = e.shared().session.tab_sessions[0].groups[0].id == s.group;
            e.check("The saved session keeps its group id", unchanged, "");
            e.tabs_mut(|tabs| {
                let extra: Vec<u64> = tabs.tabs.iter().skip(3).map(|t| t.id).collect();
                tabs.close_many(&extra);
            });
            session(e, SessionAction::Open(0, OpenMode::Replace));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let (active, reopen) = e.tabs(|t| (t.active, t.can_reopen()));
            let ok = strip(e) == BEFORE && grouped(e) == 2 && active == 2 && active_title(e) == "Gamma";
            e.check("Replace the tabs of this window", ok, strip(e));
            e.check("The replaced tabs can be reopened", reopen, "");
            s.windows = e.windows().len();
            session(e, SessionAction::Open(0, OpenMode::NewWindow));
        }),
        wait_until(Duration::from_secs(5), |s: &mut State, e| e.windows().len() > s.windows),
        frames(3),
        act(|_, e| {
            let own = e.own_id();
            let other = e.windows().into_iter().find(|w| w.id != own);
            let ok =
                other.as_ref().is_some_and(|w| w.tabs == 3 && w.groups.iter().any(|g| g.name == "Work" && g.tabs == 2));
            let detail = other.as_ref().map_or("no window".into(), |w| format!("{} tabs, {:?}", w.tabs, w.groups));
            e.check("Open in a new window: its tabs with the group", ok, detail);
            if let Some(w) = other {
                e.close_window(&w.id);
            }
        }),
        frames(3),
        act(|_, e| {
            e.tabs_mut(|tabs| {
                let first = tabs.tabs[0].id;
                tabs.close_many(&[first]);
            });
            session(e, SessionAction::Update(0));
            let ok = e.shared().session.tab_sessions.first().is_some_and(|x| x.tabs.len() == 2 && x.name == NAME);
            e.check("Save the current tabs into the session", ok, "");
            e.run(crate::commands::Cmd::TabSessions);
        }),
        frames(4),
        act(|s: &mut State, e| {
            let open = e.read(|r, _| r.has_dialog());
            e.check("The tab sessions dialog opens", open, "");
            e.note_no_capture();
            e.root(|r, window, cx| r.bench_close_dialog(window, cx));
            session(e, SessionAction::Delete(0));
            e.check("Delete the session", e.shared().session.tab_sessions.is_empty(), "");
            fs_util::remove_tree(&s.root);
        }),
    ]
}
