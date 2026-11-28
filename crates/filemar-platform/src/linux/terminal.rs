//! The desktop's terminal emulator: "Open in terminal" in a folder, and programs whose desktop entry says
//! `Terminal=true` ("Open with" vim). `$TERMINAL` first, then the standard launchers (`xdg-terminal-exec`,
//! Debian's `x-terminal-emulator`), then common terminals with their own options for the working folder (some,
//! like gnome-terminal, ignore the folder they are started in) and for a command to run.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

struct Terminal {
    name: &'static str,
    /// Option for the folder (the folder follows it); `None` = the process's working folder is enough.
    folder: Option<&'static str>,
    /// Arguments before a command to run in it (the command's own arguments follow); `None` = not known.
    run: Option<&'static [&'static str]>,
}

const fn term(name: &'static str, folder: Option<&'static str>, run: Option<&'static [&'static str]>) -> Terminal {
    Terminal { name, folder, run }
}

const WORKING_DIRECTORY: Option<&str> = Some("--working-directory=");

const TERMINALS: &[Terminal] = &[
    term("xdg-terminal-exec", None, Some(&[])),
    term("x-terminal-emulator", None, Some(&["-e"])),
    term("kgx", WORKING_DIRECTORY, Some(&["--"])),
    term("gnome-terminal", WORKING_DIRECTORY, Some(&["--"])),
    term("ptyxis", WORKING_DIRECTORY, Some(&["--"])),
    term("konsole", Some("--workdir="), Some(&["-e"])),
    term("xfce4-terminal", WORKING_DIRECTORY, Some(&["-x"])),
    term("kitty", Some("--directory="), Some(&[])),
    term("alacritty", WORKING_DIRECTORY, Some(&["-e"])),
    term("foot", WORKING_DIRECTORY, Some(&[])),
    term("wezterm", None, Some(&["start", "--"])),
    term("ghostty", WORKING_DIRECTORY, Some(&["-e"])),
    term("tilix", WORKING_DIRECTORY, None),
    term("terminator", WORKING_DIRECTORY, Some(&["-x"])),
    term("xterm", None, Some(&["-e"])),
];

/// `$TERMINAL` split into program and arguments, when set.
fn from_env() -> Option<Vec<String>> {
    let term = std::env::var("TERMINAL").ok()?;
    let parts: Vec<String> = term.split_whitespace().map(str::to_owned).collect();
    (!parts.is_empty()).then_some(parts)
}

pub(super) fn open(dir: &Path) -> io::Result<()> {
    if let Some(parts) = from_env() {
        return super::spawn::spawn_detached(&parts[0], &parts[1..], Some(dir));
    }
    for terminal in TERMINALS {
        if find_on_path(terminal.name).is_none() {
            continue;
        }
        let args = match terminal.folder {
            Some(option) => {
                // The folder's own bytes, so a name that is no UTF-8 still reaches the terminal.
                let mut arg = OsString::from(option);
                arg.push(dir);
                vec![arg]
            }
            None => Vec::new(),
        };
        return super::spawn::spawn_detached(terminal.name, &args, Some(dir));
    }
    Err(io::Error::new(io::ErrorKind::NotFound, filemar_i18n::t("platform.no_terminal_emulator")))
}

/// The terminal's command line up to the command to run in it (`["kgx", "--"]`; `$TERMINAL` takes `-e`, the
/// common convention); `None` when no terminal is installed.
pub(crate) fn run_prefix() -> Option<Vec<String>> {
    run_prefix_with(from_env(), |name| find_on_path(name).is_some())
}

fn run_prefix_with(env: Option<Vec<String>>, installed: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    if let Some(mut parts) = env {
        parts.push("-e".to_owned());
        return Some(parts);
    }
    TERMINALS.iter().filter(|t| installed(t.name)).find_map(|t| {
        let run = t.run?;
        Some(std::iter::once(t.name).chain(run.iter().copied()).map(str::to_owned).collect())
    })
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let dirs = std::env::var_os("PATH")?;
    std::env::split_paths(&dirs).map(|d| d.join(name)).find(|p| p.is_file())
}
