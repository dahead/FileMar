//! `FILEMAR_BENCH_ONLY=groups`: tab groups – members stand together behind their group, collapse and expand,
//! moving and reordering groups, ungroup and close, a group moved to a new window and back (the emptied window
//! closes and is not listed as a closed window); screenshots of the tab bar and the settings page "Tab groups".

use super::super::check::{Env, Flow, StepFn, act, frames, step};
use super::fs_util;
use crate::app::Request;
use crate::tabs::menu::TabCmd;
use filemar_core::folder_colors::Rgb;
use std::path::PathBuf;
use std::time::Duration;

const BLUE: Rgb = Rgb(0x00, 0x78, 0xd4);

#[derive(Default)]
pub struct State {
    root: PathBuf,
    group: String,
    second: String,
    moving: String,
    closed_windows: usize,
    other: String,
}

/// The tab bar as text: "Alpha,[Work]Beta,Gamma,Delta" (a group's name in brackets before its first tab).
pub fn strip(e: &Env) -> String {
    let tabs = e.app.bench_tabs();
    let mut out = Vec::new();
    let mut last: Option<&str> = None;
    for tab in &tabs.tabs {
        let mut item = String::new();
        if let Some(g) = tab.group.as_deref()
            && last != Some(g)
        {
            item = format!("[{}]", tabs.group(g).map_or("?", |g| g.name.as_str()));
        }
        last = tab.group.as_deref();
        item.push_str(&tab.title());
        out.push(item);
    }
    out.join(",")
}

pub fn index_of(e: &Env, title: &str) -> usize {
    e.app.bench_tabs().tabs.iter().position(|t| t.title() == title).unwrap_or(usize::MAX)
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("groups");
            for name in ["Alpha", "Beta", "Gamma", "Delta", "Echo", "Foxtrot"] {
                let _ = std::fs::create_dir_all(s.root.join(name));
            }
            e.shared.settings.confirm_close_tabs = false; // never written in this mode
            let tabs = e.app.bench_tabs_mut();
            let old: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
            for name in ["Alpha", "Beta", "Gamma", "Delta"] {
                let end = tabs.tabs.len();
                tabs.open(s.root.join(name), Some(end), None, false);
            }
            tabs.close_many(&old);
            tabs.activate(3);
            s.group = tabs.add_to_new_group(1).unwrap_or_default();
            tabs.add_to_group(2, &s.group.clone());
            tabs.rename_group(&s.group, "Work");
            tabs.recolor_group(&s.group, BLUE);
        }),
        frames(3),
        act(|s: &mut State, e| {
            e.check("Strip: group name before its tabs", strip(e) == "Alpha,[Work]Beta,Gamma,Delta", strip(e));
            let info = e.app.bench_tabs().group_infos();
            let ok = matches!(info.as_slice(), [g] if g.name == "Work" && g.tabs == 2 && g.color == BLUE);
            e.check("Group info: name, color, 2 tabs", ok, "");
            e.app.apply_tab_cmd(TabCmd::ToggleGroup(s.group.clone()));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let tabs = e.app.bench_tabs();
            let collapsed = tabs.group(&s.group).is_some_and(|g| g.collapsed);
            let span = tabs.group_span(&s.group);
            e.check(
                "Collapse: the group is folded, the active tab stays outside",
                collapsed && !span.contains(&tabs.active),
                "",
            );
            e.app.apply_tab_cmd(TabCmd::Activate(index_of(e, "Beta")));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let tabs = e.app.bench_tabs();
            let open = tabs.group(&s.group).is_some_and(|g| !g.collapsed);
            let active = tabs.active_tab().title() == "Beta";
            e.check("Selecting a folded tab expands the group", open && active, "");
            e.app.apply_tab_cmd(TabCmd::MoveGroup(s.group.clone(), false));
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.check("Move group left: past the neighboring tab", strip(e) == "[Work]Beta,Gamma,Alpha,Delta", strip(e));
            e.app.apply_tab_cmd(TabCmd::MoveGroup(s.group.clone(), false));
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.check(
                "Move group left at the start changes nothing",
                strip(e) == "[Work]Beta,Gamma,Alpha,Delta",
                strip(e),
            );
            e.app.apply_tab_cmd(TabCmd::MoveGroup(s.group.clone(), true));
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.check("Move group right", strip(e) == "Alpha,[Work]Beta,Gamma,Delta", strip(e));
            let i = index_of(e, "Delta");
            s.second = e.app.bench_tabs_mut().add_to_new_group(i).unwrap_or_default();
            let unnamed = e.app.bench_tabs().group(&s.second).is_some_and(|g| g.name.is_empty());
            e.check("A new group has no name", unnamed, strip(e));
            e.app.apply_tab_cmd(TabCmd::ReorderGroup(s.second.clone(), true));
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.check(
                "Reorder: the groups swap slots, the ungrouped tab stays",
                strip(e) == "Alpha,[]Delta,[Work]Beta,Gamma",
                strip(e),
            );
            e.app.apply_tab_cmd(TabCmd::Ungroup(s.second.clone()));
            e.app.apply_tab_cmd(TabCmd::CloseGroup(s.group.clone()));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let none = e.app.bench_tabs().tabs.iter().all(|t| t.group.is_none());
            e.check("Ungroup keeps its tab, close group closes its tabs", strip(e) == "Alpha,Delta" && none, strip(e));
            // A group moved to a new window.
            let tabs = e.app.bench_tabs_mut();
            for name in ["Echo", "Foxtrot"] {
                let end = tabs.tabs.len();
                tabs.open(s.root.join(name), Some(end), None, false);
            }
            s.moving = tabs.add_to_new_group(2).unwrap_or_default();
            tabs.add_to_group(3, &s.moving.clone());
            tabs.rename_group(&s.moving, "Moving");
            s.closed_windows = e.shared.session.closed_windows.len();
            e.app.apply_tab_cmd(TabCmd::MoveGroupToNewWindow(s.moving.clone()));
        }),
        step(
            |_, e| {
                if e.wait_while(e.shared.windows.len() < 2, Duration::from_secs(5)) { Flow::Wait } else { Flow::Next }
            },
        ),
        frames(3),
        act(|s: &mut State, e| {
            let own = e.app.id.clone();
            let other = e.shared.windows.iter().find(|w| w.id != own);
            let there = other.is_some_and(|w| w.tabs == 2 && w.groups.iter().any(|g| g.name == "Moving"));
            s.other = other.map(|w| w.id.clone()).unwrap_or_default();
            let gone = strip(e) == "Alpha,Delta";
            e.check("Move group to a new window: its tabs with their group there, gone here", there && gone, strip(e));
            let cmd = TabCmd::MoveGroupToWindow(s.moving.clone(), own);
            e.shared.requests.push(Request::TabCmd { window: s.other.clone(), cmd });
        }),
        step(
            |_, e| {
                if e.wait_while(e.shared.windows.len() > 1, Duration::from_secs(5)) { Flow::Wait } else { Flow::Next }
            },
        ),
        frames(3),
        act(|s: &mut State, e| {
            let back = strip(e) == "Alpha,Delta,[Moving]Echo,Foxtrot";
            let not_listed = e.shared.session.closed_windows.len() == s.closed_windows;
            e.check(
                "Moved back: the emptied window closes and is not listed as a closed window",
                back && not_listed && e.shared.windows.len() == 1,
                format!("{} windows: {}", e.shared.windows.len(), strip(e)),
            );
        }),
        act(|_, e| {
            if !e.request_capture() {
                e.note("screenshots need the CPU renderer");
            }
        }),
        frames(1),
        act(|_, e| {
            e.save_capture("groups-window");
            let ctx = e.ctx.clone();
            e.app.bench_open_settings(&ctx, crate::prefs::Page::Groups, e.shared);
        }),
        frames(4),
        act(|_, e| {
            e.request_capture();
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.save_capture("groups-settings");
            e.app.bench_close_dialog();
            fs_util::remove_tree(&s.root);
        }),
    ]
}
