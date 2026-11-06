//! Start at login: `~/.config/autostart/filemar.desktop` (freedesktop autostart specification).

use super::xdg;
use crate::AUTOSTART_SWITCH;
use std::io;
use std::path::{Path, PathBuf};

fn entry_path() -> PathBuf {
    xdg::config_home().join("autostart").join("filemar.desktop")
}

pub fn is_enabled() -> bool {
    is_enabled_at(&entry_path())
}

pub fn set(exe: Option<&Path>) -> io::Result<()> {
    set_at(&entry_path(), exe)
}

fn is_enabled_at(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else { return false };
    let off = |line: &str| line == "Hidden=true" || line == "X-GNOME-Autostart-enabled=false";
    !text.lines().map(str::trim).any(off)
}

/// Quotes an argument for an `Exec` line if needed.
pub(super) fn exec_arg(arg: &str) -> String {
    if arg.chars().any(|c| " \t\"'\\$`".contains(c)) {
        let escaped = arg.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`");
        format!("\"{escaped}\"")
    } else {
        arg.to_owned()
    }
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
    let exec = format!("{} {AUTOSTART_SWITCH}", exec_arg(&exe.to_string_lossy()));
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=filemar\nComment=File manager\nExec={exec}\nIcon=filemar\n\
         Terminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    std::fs::write(file, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enable_disable() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("autostart/filemar.desktop");
        assert!(!is_enabled_at(&file));
        set_at(&file, Some(Path::new("/opt/file mar/filemar"))).unwrap();
        assert!(is_enabled_at(&file));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("Exec=\"/opt/file mar/filemar\" --autostart\n"), "{text}");
        set_at(&file, None).unwrap();
        set_at(&file, None).unwrap();
        assert!(!is_enabled_at(&file));
    }
}
