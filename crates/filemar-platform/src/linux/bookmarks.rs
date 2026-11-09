//! Editing the GTK bookmarks (`~/.config/gtk-3.0/bookmarks`) in place, so Nautilus and the GTK file dialog see the
//! same list as filemar. Lines filemar does not list (other schemes such as `sftp://`) keep their place, labels
//! stay with their folder. The file is written to a temporary file next to it and renamed over it.

use super::xdg;
use crate::BookmarkEdit;
use std::io;
use std::path::{Path, PathBuf};

/// The GTK bookmarks file.
pub fn file() -> PathBuf {
    xdg::config_home().join("gtk-3.0/bookmarks")
}

/// Applies `edit` to the bookmarks file (created when missing).
pub fn edit(edit: &BookmarkEdit) -> io::Result<()> {
    let path = file();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let Some(changed) = edit_text(&text, edit) else { return Ok(()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("filemar-tmp");
    std::fs::write(&temp, changed)?;
    std::fs::rename(&temp, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// The folder a bookmark line points to (`file:///path optional label`).
fn line_path(line: &str) -> Option<PathBuf> {
    let uri = line.split_once(' ').map_or(line, |(uri, _)| uri);
    xdg::uri_to_path(uri.trim())
}

/// The bookmarks text after `edit`; `None` when nothing changes.
fn edit_text(text: &str, edit: &BookmarkEdit) -> Option<String> {
    let mut lines: Vec<String> = text.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
    let is = |line: &str, path: &Path| line_path(line).is_some_and(|p| p == path);
    match edit {
        BookmarkEdit::Remove(path) => {
            let before = lines.len();
            lines.retain(|line| !is(line, path));
            if lines.len() == before {
                return None;
            }
        }
        BookmarkEdit::Move(path, to) => {
            // Folder bookmarks are reordered among themselves; the slots of the other lines stay.
            let slots: Vec<usize> = (0..lines.len()).filter(|&i| line_path(&lines[i]).is_some()).collect();
            let mut folders: Vec<String> = slots.iter().map(|&i| lines[i].clone()).collect();
            let from = folders.iter().position(|line| is(line, path))?;
            let to = (*to).min(folders.len() - 1);
            if from == to {
                return None;
            }
            let line = folders.remove(from);
            folders.insert(to, line);
            for (slot, line) in slots.into_iter().zip(folders) {
                lines[slot] = line;
            }
        }
        BookmarkEdit::Add(paths) => {
            let mut added = false;
            for path in paths {
                if !lines.iter().any(|line| is(line, path)) {
                    lines.push(xdg::file_uri(path));
                    added = true;
                }
            }
            if !added {
                return None;
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "file:///home/u/a A\nsftp://host/x\nfile:///home/u/b\nfile:///home/u/c%20d C D\n";

    fn edited(edit: BookmarkEdit) -> Option<String> {
        edit_text(TEXT, &edit)
    }

    #[test]
    fn remove_keeps_other_lines_and_labels() {
        let out = edited(BookmarkEdit::Remove("/home/u/b".into()));
        assert_eq!(out.as_deref(), Some("file:///home/u/a A\nsftp://host/x\nfile:///home/u/c%20d C D\n"));
    }

    #[test]
    fn removing_a_missing_folder_changes_nothing() {
        assert_eq!(edited(BookmarkEdit::Remove("/nope".into())), None);
    }

    #[test]
    fn move_reorders_folders_around_other_schemes() {
        let out = edited(BookmarkEdit::Move("/home/u/c d".into(), 0));
        assert_eq!(
            out.as_deref(),
            Some("file:///home/u/c%20d C D\nsftp://host/x\nfile:///home/u/a A\nfile:///home/u/b\n")
        );
    }

    #[test]
    fn add_skips_folders_already_bookmarked() {
        let out = edited(BookmarkEdit::Add(vec!["/home/u/a".into(), "/srv/new dir".into()]));
        assert_eq!(
            out.as_deref().map(|t| t.ends_with("file:///home/u/b\nfile:///home/u/c%20d C D\nfile:///srv/new%20dir\n")),
            Some(true)
        );
        assert_eq!(edited(BookmarkEdit::Add(vec!["/home/u/b".into()])), None);
    }

    #[test]
    fn add_to_an_empty_file() {
        assert_eq!(edit_text("", &BookmarkEdit::Add(vec!["/x".into()])).as_deref(), Some("file:///x\n"));
    }
}
