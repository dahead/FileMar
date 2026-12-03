//! The tokens of a command line and filemar's own switches, shared by the parser and the resolver.

/// filemar's own switch: a new window instead of a tab in the running instance's window.
pub const NEW_WINDOW_SWITCH: &str = "--new-window";

/// filemar's switch for a restart: `--from-pid=<id>`, the process being replaced (it waits for that one to quit).
pub const FROM_PID_SWITCH: &str = "--from-pid";

/// The tokens of a command line, not yet resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// The folder (or file, shell folder, URL) to show.
    pub path: Option<String>,
    /// The item to select (`/select,<item>`): its folder is shown with it selected.
    pub select: Option<String>,
    /// [`NEW_WINDOW_SWITCH`] was given.
    pub new_window: bool,
    /// Other `--switches`, lowercase (autostart, restart).
    pub switches: Vec<String>,
}

impl Args {
    pub fn has_switch(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }

    /// The process id of [`FROM_PID_SWITCH`].
    pub fn from_pid(&self) -> Option<filemar_fs::ids::Pid> {
        self.switches.iter().find_map(|s| s.strip_prefix(FROM_PID_SWITCH)?.strip_prefix('=')?.parse().ok())
    }
}
