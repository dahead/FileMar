//! Start at login: `~/.config/autostart/filemar.desktop` (freedesktop autostart specification).

use super::xdg;
use filemar_core::launch::Switch;
use std::io;
use std::path::{Path, PathBuf};

fn entry_path() -> PathBuf {
    xdg::config_home().join("autostart").join("filemar.desktop")
}

pub(crate) fn is_enabled() -> bool {
    is_enabled_at(&entry_path())
}

pub(super) fn set(exe: Option<&Path>) -> io::Result<()> {
    set_at(&entry_path(), exe)
}

fn is_enabled_at(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else { return false };
    let off = |line: &str| line == "Hidden=true" || line == "X-GNOME-Autostart-enabled=false";
    !text.lines().map(str::trim).any(off)
}

fn set_at(file: &Path, exe: Option<&Path>) -> io::Result<()> {
    let Some(exe) = exe else {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let exec = format!("{} {}", super::desktop_entry::exec_arg(&exe.to_string_lossy()), Switch::Autostart);
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=filemar\nComment=File manager\nExec={exec}\nIcon=filemar\n\
         Terminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    std::fs::write(file, text)
}
