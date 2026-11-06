//! The self-test's groups (`FILEMAR_BENCH_ONLY=load,sort,…`, default all) and its command scenarios: sequences of
//! commands on the 100k folder whose cost is the frame that shows each result.

use crate::commands::Cmd;
use filemar_core::settings::ViewMode;

/// Groups in the order they run. `start` and the first load of the 100k folder always run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Load,
    Sort,
    Filter,
    Render,
    Scenario(usize),
    Search,
}

pub const NAMES: &[(&str, Group)] = &[
    ("load", Group::Load),
    ("sort", Group::Sort),
    ("filter", Group::Filter),
    ("render", Group::Render),
    ("zoom", Group::Scenario(0)),
    ("commands", Group::Scenario(1)),
    ("tabs", Group::Scenario(2)),
    ("palette", Group::Scenario(3)),
    ("settings", Group::Scenario(4)),
    ("search", Group::Search),
];

#[derive(Clone, Copy)]
pub enum Action {
    Run(Cmd),
    /// Close the open dialog (settings).
    CloseDialog,
}

pub struct Scenario {
    pub label: &'static str,
    pub actions: &'static [Action],
}

use Action::{CloseDialog, Run};

pub static SCENARIOS: &[Scenario] = &[
    Scenario {
        label: "Zoom through the views (100k)",
        actions: &[
            Run(Cmd::Zoom(true)),
            Run(Cmd::Zoom(true)),
            Run(Cmd::Zoom(true)),
            Run(Cmd::Zoom(true)),
            Run(Cmd::Zoom(false)),
            Run(Cmd::Zoom(false)),
            Run(Cmd::Zoom(false)),
            Run(Cmd::Zoom(false)),
            Run(Cmd::View(ViewMode::Details)),
        ],
    },
    Scenario {
        label: "Toggle panes and view options",
        actions: &[
            Run(Cmd::Sidebar),
            Run(Cmd::Sidebar),
            Run(Cmd::PreviewPane),
            Run(Cmd::PreviewPane),
            Run(Cmd::HiddenItems),
            Run(Cmd::HiddenItems),
            Run(Cmd::AlwaysShowMenuBar),
            Run(Cmd::AlwaysShowMenuBar),
        ],
    },
    Scenario {
        label: "Tabs: duplicate, switch, close",
        actions: &[
            Run(Cmd::DuplicateTab),
            Run(Cmd::DuplicateTab),
            Run(Cmd::DuplicateTab),
            Run(Cmd::PreviousTab),
            Run(Cmd::NextTab),
            Run(Cmd::SwitchTab(1)),
            Run(Cmd::SwitchTab(9)),
            Run(Cmd::CloseTab),
            Run(Cmd::CloseTab),
            Run(Cmd::CloseTab),
        ],
    },
    Scenario {
        label: "Command palette open / close",
        actions: &[Run(Cmd::CommandPalette), Run(Cmd::CommandPalette), Run(Cmd::QuickJump), Run(Cmd::QuickJump)],
    },
    Scenario {
        label: "Settings window open / close",
        actions: &[Run(Cmd::Settings), CloseDialog, Run(Cmd::Settings), CloseDialog],
    },
];

/// The groups selected by `FILEMAR_BENCH_ONLY` (all without it); unknown names are reported.
pub fn selected() -> (Vec<Group>, Vec<String>) {
    let Some(only) = std::env::var("FILEMAR_BENCH_ONLY").ok().filter(|v| !v.trim().is_empty()) else {
        return (NAMES.iter().map(|&(_, g)| g).collect(), Vec::new());
    };
    let mut groups = Vec::new();
    let mut unknown = Vec::new();
    for name in only.split([',', ' ', ';']).map(str::trim).filter(|n| !n.is_empty()) {
        match NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some(&(_, group)) => groups.push(group),
            None => unknown.push(name.to_owned()),
        }
    }
    // Keep the fixed order.
    groups.sort_by_key(|g| NAMES.iter().position(|(_, n)| n == g));
    groups.dedup();
    (groups, unknown)
}
