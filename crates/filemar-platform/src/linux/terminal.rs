//! "Open in terminal": the desktop's terminal emulator in a folder. `$TERMINAL` first, then the standard
//! launchers (`xdg-terminal-exec`, Debian's `x-terminal-emulator`), then common terminals with their own
//! working-folder option (some, like gnome-terminal, ignore the folder they are started in).

use std::io;
use std::path::{Path, PathBuf};

/// Known terminals and how to give them the folder; `None` = the process's working folder is enough.
const TERMINALS: &[(&str, Option<&str>)] = &[
    ("xdg-terminal-exec", None),
    ("x-terminal-emulator", None),
    ("kgx", Some("--working-directory=")),
    ("gnome-terminal", Some("--working-directory=")),
    ("ptyxis", Some("--working-directory=")),
    ("konsole", Some("--workdir=")),
    ("xfce4-terminal", Some("--working-directory=")),
    ("kitty", Some("--directory=")),
    ("alacritty", Some("--working-directory=")),
    ("foot", Some("--working-directory=")),
    ("wezterm", None),
    ("ghostty", Some("--working-directory=")),
    ("tilix", Some("--working-directory=")),
    ("terminator", Some("--working-directory=")),
    ("xterm", None),
];

pub fn open(dir: &Path) -> io::Result<()> {
    if let Ok(term) = std::env::var("TERMINAL")
        && !term.trim().is_empty()
    {
        let mut parts = term.split_whitespace().map(str::to_owned);
        if let Some(program) = parts.next() {
            return super::shell::spawn_detached(&program, &parts.collect::<Vec<_>>(), Some(dir));
        }
    }
    for (name, option) in TERMINALS {
        if find_on_path(name).is_none() {
            continue;
        }
        let args = match option {
            Some(option) => vec![format!("{option}{}", dir.display())],
            None => Vec::new(),
        };
        return super::shell::spawn_detached(name, &args, Some(dir));
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "no terminal emulator found (set $TERMINAL)"))
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let dirs = std::env::var_os("PATH")?;
    std::env::split_paths(&dirs).map(|d| d.join(name)).find(|p| p.is_file())
}
