//! "Open folders with filemar": filemar as the default application for `inode/directory` in the user's
//! `mimeapps.list`. A desktop entry is written to `~/.local/share/applications` when no installed one exists
//! (AppImage, a build started from its folder).

use super::desktop_entry::list_entries;
use super::xdg;
use std::io;
use std::path::{Path, PathBuf};

const DESKTOP_ID: &str = "filemar.desktop";
const MIME: &str = "inode/directory";
const GROUP: &str = "[Default Applications]";

fn mimeapps() -> PathBuf {
    xdg::config_home().join("mimeapps.list")
}

pub fn is_default() -> bool {
    let text = std::fs::read_to_string(mimeapps()).unwrap_or_default();
    list_entries(&text, GROUP, MIME).first().is_some_and(|id| id == DESKTOP_ID)
}

pub fn set(exe: Option<&Path>) -> io::Result<()> {
    let path = mimeapps();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(exe) = exe {
        ensure_desktop_entry(exe)?;
    } else if !is_default() {
        return Ok(());
    }
    let updated = with_default(&text, MIME, exe.map(|_| DESKTOP_ID));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, updated)
}

/// An installed `filemar.desktop`, or one written for `exe` into the user's applications folder.
fn ensure_desktop_entry(exe: &Path) -> io::Result<()> {
    let installed = std::iter::once(xdg::data_home())
        .chain(xdg::data_dirs())
        .any(|d| d.join("applications").join(DESKTOP_ID).is_file());
    if installed {
        return Ok(());
    }
    let dir = xdg::data_home().join("applications");
    std::fs::create_dir_all(&dir)?;
    let exec = super::autostart::exec_arg(&exe.to_string_lossy());
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=filemar\nGenericName=File Manager\nExec={exec} %U\nIcon=filemar\n\
         Terminal=false\nCategories=System;FileTools;FileManager;\nMimeType=inode/directory;\n"
    );
    std::fs::write(dir.join(DESKTOP_ID), text)
}

/// `text` (a `mimeapps.list`) with the default of `mime` set to `id`, or removed with `None`.
fn with_default(text: &str, mime: &str, id: Option<&str>) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut in_group = false;
    let mut written = false;
    let key = format!("{mime}=");
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if in_group
                && !written
                && let Some(id) = id
            {
                out.push_str(&format!("{key}{id};\n"));
                written = true;
            }
            in_group = trimmed == GROUP;
        } else if in_group && trimmed.starts_with(&key) {
            if let Some(id) = id.filter(|_| !written) {
                out.push_str(&format!("{key}{id};\n"));
                written = true;
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !written && let Some(id) = id {
        if !in_group {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(GROUP);
            out.push('\n');
        }
        out.push_str(&format!("{key}{id};\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_and_removes_the_default() {
        let text = "[Added Associations]\ntext/plain=a.desktop;\n\n[Default Applications]\ninode/directory=org.gnome.Nautilus.desktop;\ntext/plain=b.desktop;\n";
        let set = with_default(text, MIME, Some(DESKTOP_ID));
        assert_eq!(list_entries(&set, GROUP, MIME), [DESKTOP_ID]);
        assert_eq!(list_entries(&set, GROUP, "text/plain"), ["b.desktop"]);
        assert_eq!(list_entries(&set, "[Added Associations]", "text/plain"), ["a.desktop"]);
        let removed = with_default(&set, MIME, None);
        assert!(list_entries(&removed, GROUP, MIME).is_empty());
        assert_eq!(list_entries(&removed, GROUP, "text/plain"), ["b.desktop"]);
    }

    #[test]
    fn adds_the_group_when_missing() {
        let set = with_default("[Added Associations]\nx/y=a.desktop;\n", MIME, Some(DESKTOP_ID));
        assert_eq!(list_entries(&set, GROUP, MIME), [DESKTOP_ID]);
        assert_eq!(list_entries(&with_default("", MIME, Some(DESKTOP_ID)), GROUP, MIME), [DESKTOP_ID]);
    }
}
