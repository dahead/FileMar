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
    /// Functional self-test `usize` of [`super::checks::ALL`]; runs only when named.
    Check(usize),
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
    ("landscape", Group::Scenario(5)),
    ("compare", Group::Scenario(6)),
    ("search", Group::Search),
    // Functional self-tests (`super::checks::ALL`, same order); "windows" and "exit" end the process.
    ("fileops", Group::Check(0)),
    ("groups", Group::Check(1)),
    ("sessions", Group::Check(2)),
    ("rename", Group::Check(3)),
    ("zip", Group::Check(4)),
    ("typeahead", Group::Check(5)),
    ("network", Group::Check(6)),
    ("shell", Group::Check(7)),
    ("show", Group::Check(8)),
    ("memory", Group::Check(9)),
    ("keyboard", Group::Check(10)),
    ("reload", Group::Check(11)),
    ("tags", Group::Check(12)),
    ("queue", Group::Check(13)),
    ("comparefiles", Group::Check(14)),
    ("windows", Group::Check(15)),
    ("exit", Group::Check(16)),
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
    Scenario {
        // Zoom moves the camera here: every step is a frame of the moved landscape (4,096 blocks of the folder).
        label: "3D landscape: switch, move the camera, back (100k)",
        actions: &[
            Run(Cmd::View(ViewMode::Landscape)),
            Run(Cmd::Zoom(true)),
            Run(Cmd::Zoom(true)),
            Run(Cmd::Zoom(true)),
            Run(Cmd::Zoom(false)),
            Run(Cmd::Zoom(false)),
            Run(Cmd::Zoom(false)),
            Run(Cmd::View(ViewMode::Details)),
        ],
    },
    Scenario {
        // The other half of the split view opens on the 100k folder too; the comparison runs on a worker, so none of
        // these frames may pay for it.
        label: "Compare the two lists: on, select differences, off (100k)",
        actions: &[Run(Cmd::CompareLists), Run(Cmd::SelectDifferences), Run(Cmd::CompareLists), Run(Cmd::SplitView)],
    },
];

/// The groups selected by `FILEMAR_BENCH_ONLY` (without it: all measurements, no functional self-test); unknown
/// names are reported.
pub fn selected() -> (Vec<Group>, Vec<String>) {
    let Some(only) = std::env::var("FILEMAR_BENCH_ONLY").ok().filter(|v| !v.trim().is_empty()) else {
        let all = NAMES.iter().map(|&(_, g)| g).filter(|g| !matches!(g, Group::Check(_)));
        return (all.collect(), Vec::new());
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
