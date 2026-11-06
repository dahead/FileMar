//! Shells: what the platform layer detects ([`ShellInfo`]) and the command that changes a shell's folder
//! (used when the shell follows the tab's folder).

use std::path::PathBuf;

/// How a shell expects a `cd` command to be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellFamily {
    /// sh, bash, zsh, fish, ksh …
    Posix,
    /// PowerShell 7 and Windows PowerShell.
    PowerShell,
    /// Windows Command Prompt.
    Cmd,
    /// Shells filemar does not send commands to (e.g. WSL, where Windows paths do not apply).
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellInfo {
    /// Stable id saved in settings and session (`bash`, `pwsh`, `cmd` …).
    pub id: String,
    /// Display name (`bash`, `PowerShell 7`, `Command Prompt`).
    pub name: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub family: ShellFamily,
}

/// The input that makes a shell of `family` change to `path` (ending with Enter), or `None` for shells filemar
/// does not drive.
pub fn cd_command(family: ShellFamily, path: &str) -> Option<String> {
    if path.contains(['\n', '\r']) {
        return None;
    }
    Some(match family {
        // The leading space keeps the command out of the history where the shell is set up for it.
        ShellFamily::Posix => format!(" cd -- '{}'\r", path.replace('\'', r"'\''")),
        ShellFamily::PowerShell => format!("Set-Location -LiteralPath '{}'\r", path.replace('\'', "''")),
        ShellFamily::Cmd if !path.contains('"') => format!("cd /d \"{path}\"\r"),
        ShellFamily::Cmd | ShellFamily::Other => return None,
    })
}

/// The shell for `id` among `shells`, else the first one (the platform's default).
pub fn find<'a>(shells: &'a [ShellInfo], id: &str) -> Option<&'a ShellInfo> {
    shells.iter().find(|s| s.id == id).or_else(|| shells.first())
}
