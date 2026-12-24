//! The tokens of a command line read into [`Args`], and the switches they carry: filemar's own ([`Switch`]) and
//! Explorer's ([`ExplorerSwitch`]).

use filemar_fs::ids::Pid;
use std::fmt;

/// filemar's own switches (`--name`, any case on input).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Switch {
    /// `--new-window`: a new window instead of a tab in the running instance's window.
    NewWindow,
    /// `--from-pid=<id>`: the process a restart replaces (it waits for that one to quit).
    FromPid(Pid),
    /// `--autostart`: started at login.
    Autostart,
    /// `--wait-instance`: a restart (update, administrator rights) – wait for the old process, bring back its tabs.
    Restart,
    /// `--version`: print filemar's version and quit, without a window.
    Version,
    /// Another `--switch`, lowercase; passed on, otherwise ignored.
    Other(String),
}

const NEW_WINDOW: &str = "--new-window";
const FROM_PID: &str = "--from-pid";
const AUTOSTART: &str = "--autostart";
const RESTART: &str = "--wait-instance";
const VERSION: &str = "--version";

impl Switch {
    /// The switch written `token` (any case); `None` when it does not start with `--`.
    pub fn parse(token: &str) -> Option<Switch> {
        let lower = token.to_ascii_lowercase();
        if !lower.starts_with("--") {
            return None;
        }
        let pid = lower.strip_prefix(FROM_PID).and_then(|v| v.strip_prefix('=')).and_then(|v| v.parse().ok());
        Some(match (lower.as_str(), pid) {
            (_, Some(pid)) => Switch::FromPid(pid),
            (NEW_WINDOW, None) => Switch::NewWindow,
            (AUTOSTART, None) => Switch::Autostart,
            (RESTART, None) => Switch::Restart,
            (VERSION, None) => Switch::Version,
            (_, None) => Switch::Other(lower),
        })
    }
}

/// As written on a command line.
impl fmt::Display for Switch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Switch::NewWindow => f.write_str(NEW_WINDOW),
            Switch::FromPid(pid) => write!(f, "{FROM_PID}={pid}"),
            Switch::Autostart => f.write_str(AUTOSTART),
            Switch::Restart => f.write_str(RESTART),
            Switch::Version => f.write_str(VERSION),
            Switch::Other(text) => f.write_str(text),
        }
    }
}

/// Explorer's switches (any case). `/root` and `/e` simply show the folder that follows; `/idlist` takes a shell
/// item handle (`:1234:5678`) that filemar cannot read and skips; `/n` and `/separate` ask for a window of its own,
/// which filemar's folders get anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplorerSwitch {
    /// `/select`: the token after it is the item to select.
    Select,
    E,
    Root,
    N,
    Separate,
    IdList,
}

impl ExplorerSwitch {
    const ALL: [ExplorerSwitch; 6] = [
        ExplorerSwitch::Select,
        ExplorerSwitch::E,
        ExplorerSwitch::Root,
        ExplorerSwitch::N,
        ExplorerSwitch::Separate,
        ExplorerSwitch::IdList,
    ];

    fn text(self) -> &'static str {
        match self {
            ExplorerSwitch::Select => "/select",
            ExplorerSwitch::E => "/e",
            ExplorerSwitch::Root => "/root",
            ExplorerSwitch::N => "/n",
            ExplorerSwitch::Separate => "/separate",
            ExplorerSwitch::IdList => "/idlist",
        }
    }

    /// The switch written `token` (any case).
    pub fn parse(token: &str) -> Option<ExplorerSwitch> {
        ExplorerSwitch::ALL.into_iter().find(|s| s.text().eq_ignore_ascii_case(token))
    }
}

/// The tokens of a command line, not yet resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// The folder (or file, shell folder, URL) to show, as given.
    pub path: Option<String>,
    /// The item to select (`/select,<item>`), as given: its folder is shown with it selected.
    pub select: Option<String>,
    /// filemar's switches, in the order given.
    pub switches: Vec<Switch>,
}

impl Args {
    pub fn has(&self, switch: &Switch) -> bool {
        self.switches.contains(switch)
    }

    /// The process a restart replaces ([`Switch::FromPid`]).
    pub fn from_pid(&self) -> Option<Pid> {
        self.switches.iter().find_map(|s| match s {
            Switch::FromPid(pid) => Some(*pid),
            Switch::NewWindow | Switch::Autostart | Switch::Restart | Switch::Version | Switch::Other(_) => None,
        })
    }
}
