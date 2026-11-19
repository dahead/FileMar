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
    // Only a missing file starts empty: one that cannot be read (not UTF-8, no permission) would be replaced with
    // filemar's line alone, and every other association of the user would be gone.
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if let Some(exe) = exe {
        ensure_desktop_entry(exe)?;
    } else if !is_default() {
        return Ok(());
    }
    let updated = with_default(&text, MIME, DESKTOP_ID, exe.is_some());
    // Complete or the old file (the desktop reads it any time); a link to it (dotfiles) stays a link.
    filemar_core::store::write_atomic(&path, updated.as_bytes())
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

/// `text` (a `mimeapps.list`) with `id` first among the defaults of `mime` (`on`), or taken out of them; the
/// other applications of the line stay (a line left empty goes).
fn with_default(text: &str, mime: &str, id: &str, on: bool) -> String {
    let line = |others: &[&str]| -> Option<String> {
        let ids: Vec<&str> = on.then_some(id).into_iter().chain(others.iter().copied().filter(|o| *o != id)).collect();
        (!ids.is_empty()).then(|| format!("{mime}={};\n", ids.join(";")))
    };
    let mut out = String::with_capacity(text.len() + 64);
    let mut in_group = false;
    let mut written = false;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with('[') {
            if in_group && !written {
                out.extend(line(&[]));
                written = true;
            }
            in_group = trimmed == GROUP;
        } else if in_group
            && let Some((key, value)) = trimmed.split_once('=')
            && key.trim() == mime
        {
            if !written {
                let others: Vec<&str> = value.split(';').map(str::trim).filter(|v| !v.is_empty()).collect();
                out.extend(line(&others));
                written = true;
            }
            continue;
        }
        out.push_str(raw);
        out.push('\n');
    }
    if !written && let Some(entry) = line(&[]) {
        if !in_group {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(GROUP);
            out.push('\n');
        }
        out.push_str(&entry);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_and_removes_the_default() {
        let text = "[Added Associations]\ntext/plain=a.desktop;\n\n[Default Applications]\ninode/directory=org.gnome.Nautilus.desktop;\ntext/plain=b.desktop;\n";
        let set = with_default(text, MIME, DESKTOP_ID, true);
        assert_eq!(list_entries(&set, GROUP, MIME), [DESKTOP_ID, "org.gnome.Nautilus.desktop"]);
        assert_eq!(list_entries(&set, GROUP, "text/plain"), ["b.desktop"]);
        assert_eq!(list_entries(&set, "[Added Associations]", "text/plain"), ["a.desktop"]);
        assert_eq!(with_default(&set, MIME, DESKTOP_ID, true), set, "set twice: one entry");
        let removed = with_default(&set, MIME, DESKTOP_ID, false);
        assert_eq!(list_entries(&removed, GROUP, MIME), ["org.gnome.Nautilus.desktop"]);
        assert_eq!(list_entries(&removed, GROUP, "text/plain"), ["b.desktop"]);
    }

    /// Turning "Open folders with filemar" off deleted the whole line, with the other applications on it.
    #[test]
    fn turning_off_keeps_the_other_applications() {
        let text = "[Default Applications]\ninode/directory=filemar.desktop;nemo.desktop;\n";
        let removed = with_default(text, MIME, DESKTOP_ID, false);
        assert_eq!(list_entries(&removed, GROUP, MIME), ["nemo.desktop"]);
        let alone = with_default("[Default Applications]\ninode/directory=filemar.desktop;\n", MIME, DESKTOP_ID, false);
        assert_eq!(alone, "[Default Applications]\n");
    }

    #[test]
    fn adds_the_group_when_missing() {
        let set = with_default("[Added Associations]\nx/y=a.desktop;\n", MIME, DESKTOP_ID, true);
        assert_eq!(list_entries(&set, GROUP, MIME), [DESKTOP_ID]);
        assert_eq!(list_entries(&with_default("", MIME, DESKTOP_ID, true), GROUP, MIME), [DESKTOP_ID]);
        assert_eq!(with_default("", MIME, DESKTOP_ID, false), "");
    }
}
