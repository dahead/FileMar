//! `FILEMAR_BENCH_ONLY=groups`: tab groups – members stand together behind their group, collapse and expand,
//! moving and reordering groups, ungroup and close, a group moved to a new window and back (the emptied window
//! closes and is not listed as a closed window); the settings page "Tab groups" opens.

use super::super::check::{Env, StepFn, act, frames, wait_until};
use super::fs_util;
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
    e.tabs(|tabs| {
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
            item.push_str(&tab.folder_title());
            out.push(item);
        }
        out.join(",")
    })
}

pub fn index_of(e: &Env, title: &str) -> usize {
    e.tabs(|tabs| tabs.tabs.iter().position(|t| t.folder_title() == title).unwrap_or(usize::MAX))
}

/// Replaces the window's tabs by tabs showing `names` below `root` (in this order).
pub fn replace_tabs(e: &mut Env, root: &std::path::Path, names: &[&str]) {
    let paths: Vec<PathBuf> = names.iter().map(|n| root.join(n)).collect();
    e.tabs_mut(|tabs| {
        let old: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
        for path in paths {
            let end = tabs.tabs.len();
            tabs.open(path, Some(end), None, false);
        }
        tabs.close_many(&old);
        tabs.keep_groups(&[]);
    });
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.root = fs_util::fresh_root("groups");
            for name in ["Alpha", "Beta", "Gamma", "Delta", "Echo", "Foxtrot"] {
                let _ = std::fs::create_dir_all(s.root.join(name));
            }
            e.shared_mut(|s| s.settings.confirm_close_tabs = false); // never written in this mode
            replace_tabs(e, &s.root, &["Alpha", "Beta", "Gamma", "Delta"]);
            s.group = e.tabs_mut(|tabs| {
                tabs.activate(3);
                let group = tabs.add_to_new_group(1).unwrap_or_default();
                tabs.add_to_group(2, &group);
                tabs.rename_group(&group, "Work");
                tabs.recolor_group(&group, BLUE);
                group
            });
        }),
        frames(3),
        act(|s: &mut State, e| {
            e.check("Strip: group name before its tabs", strip(e) == "Alpha,[Work]Beta,Gamma,Delta", strip(e));
            let info = e.tabs(|t| t.group_infos());
            let ok = matches!(info.as_slice(), [g] if g.name == "Work" && g.tabs == 2 && g.color == BLUE);
            e.check("Group info: name, color, 2 tabs", ok, "");
            e.tab_cmd(TabCmd::ToggleGroup(s.group.clone()));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let (collapsed, outside) = e.tabs(|tabs| {
                let collapsed = tabs.group(&s.group).is_some_and(|g| g.collapsed);
                (collapsed, !tabs.group_span(&s.group).contains(&tabs.active))
            });
            e.check("Collapse: the group is folded, the active tab stays outside", collapsed && outside, "");
            let beta = e.tab_id(index_of(e, "Beta"));
            e.tab_cmd(TabCmd::Activate(beta));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let (open, active) = e.tabs(|tabs| {
                (tabs.group(&s.group).is_some_and(|g| !g.collapsed), tabs.active_tab().folder_title() == "Beta")
            });
            e.check("Selecting a folded tab expands the group", open && active, "");
            e.tab_cmd(TabCmd::MoveGroup(s.group.clone(), false));
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.check("Move group left: past the neighboring tab", strip(e) == "[Work]Beta,Gamma,Alpha,Delta", strip(e));
            e.tab_cmd(TabCmd::MoveGroup(s.group.clone(), false));
        }),
        frames(1),
        act(|s: &mut State, e| {
            let same = strip(e) == "[Work]Beta,Gamma,Alpha,Delta";
            e.check("Move group left at the start changes nothing", same, strip(e));
            e.tab_cmd(TabCmd::MoveGroup(s.group.clone(), true));
        }),
        frames(1),
        act(|s: &mut State, e| {
            e.check("Move group right", strip(e) == "Alpha,[Work]Beta,Gamma,Delta", strip(e));
            let i = index_of(e, "Delta");
            s.second = e.tabs_mut(|tabs| tabs.add_to_new_group(i).unwrap_or_default());
            let unnamed = e.tabs(|tabs| tabs.group(&s.second).is_some_and(|g| g.name.is_empty()));
            e.check("A new group has no name", unnamed, strip(e));
            e.tab_cmd(TabCmd::ReorderGroup(s.second.clone(), true));
        }),
        frames(1),
        act(|s: &mut State, e| {
            let swapped = strip(e) == "Alpha,[]Delta,[Work]Beta,Gamma";
            e.check("Reorder: the groups swap slots, the ungrouped tab stays", swapped, strip(e));
            e.tab_cmd(TabCmd::Ungroup(s.second.clone()));
            e.tab_cmd(TabCmd::CloseGroup(s.group.clone()));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let none = e.tabs(|tabs| tabs.tabs.iter().all(|t| t.group.is_none()));
            e.check("Ungroup keeps its tab, close group closes its tabs", strip(e) == "Alpha,Delta" && none, strip(e));
            // A group moved to a new window.
            let paths = [s.root.join("Echo"), s.root.join("Foxtrot")];
            s.moving = e.tabs_mut(|tabs| {
                for path in paths {
                    let end = tabs.tabs.len();
                    tabs.open(path, Some(end), None, false);
                }
                let group = tabs.add_to_new_group(2).unwrap_or_default();
                tabs.add_to_group(3, &group);
                tabs.rename_group(&group, "Moving");
                group
            });
            s.closed_windows = e.shared().session.closed_windows.len();
            e.tab_cmd(TabCmd::MoveGroupToNewWindow(s.moving.clone()));
        }),
        wait_until(Duration::from_secs(5), |_, e| e.windows().len() >= 2),
        frames(3),
        act(|s: &mut State, e| {
            let own = e.own_id();
            let windows = e.windows();
            let other = windows.iter().find(|w| w.id != own);
            let there = other.is_some_and(|w| w.tabs == 2 && w.groups.iter().any(|g| g.name == "Moving"));
            s.other = other.map(|w| w.id.clone()).unwrap_or_default();
            let gone = strip(e) == "Alpha,Delta";
            e.check("Move group to a new window: its tabs with their group there, gone here", there && gone, strip(e));
            let other = s.other.clone();
            e.tab_cmd_in(&other, TabCmd::MoveGroupToWindow(s.moving.clone(), own));
        }),
        wait_until(Duration::from_secs(5), |_, e| e.windows().len() <= 1),
        frames(3),
        act(|s: &mut State, e| {
            let back = strip(e) == "Alpha,Delta,[Moving]Echo,Foxtrot";
            let not_listed = e.shared().session.closed_windows.len() == s.closed_windows;
            let open = e.windows().len();
            e.check(
                "Moved back: the emptied window closes and is not listed as a closed window",
                back && not_listed && open == 1,
                format!("{open} windows: {}", strip(e)),
            );
            e.note_no_capture();
            e.root(|r, window, cx| r.bench_open_settings(crate::prefs::Page::Windows, window, cx));
        }),
        frames(4),
        act(|s: &mut State, e| {
            let open = e.read(|r, _| r.has_dialog());
            e.check("The settings page \"Windows and tabs\" with the tab groups opens", open, "");
            e.root(|r, window, cx| r.bench_close_dialog(window, cx));
            fs_util::remove_tree(&s.root);
        }),
    ]
}
