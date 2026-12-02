//! Programs that can open a folder, offered in the settings for "Open with ▸" on folders: the desktop entries of file
//! managers, terminals and editors, and every entry that handles folders (`inode/directory`).

use super::desktop_entry::{self, DesktopEntry};
use super::xdg;
use crate::types::FolderProgram;
use std::collections::HashSet;
use std::path::Path;

/// Categories of desktop entries that make sense for a folder.
const CATEGORIES: [&str; 4] = ["FileManager", "TerminalEmulator", "TextEditor", "IDE"];

pub(super) fn find() -> Vec<FolderProgram> {
    let mut scan = Scan { langs: xdg::languages(), seen: HashSet::new(), found: Vec::new() };
    // The user's own entries come first in the data folders and win over the system's of the same id.
    for dir in xdg::data_dirs().into_iter().map(|d| d.join("applications")) {
        scan.folder(&dir, "", 0);
    }
    let mut found = scan.found;
    found.sort_by_key(|p| p.name.to_lowercase());
    found.dedup_by(|a, b| a.name == b.name);
    found
}

/// Deepest subfolder of `applications` read: a link between folders could otherwise lead around in a circle.
const MAX_DEPTH: u32 = 4;

/// The desktop entries read so far.
struct Scan {
    langs: Vec<String>,
    /// Desktop file IDs already taken (an earlier data folder wins).
    seen: HashSet<String>,
    found: Vec<FolderProgram>,
}

impl Scan {
    /// The entries in `dir` and its subfolders. An entry in a subfolder has the subfolder in its desktop file ID with
    /// `-` for `/` (`applications/kde4/okular.desktop` is `kde4-okular.desktop`), `prefix` is that part so far.
    fn folder(&mut self, dir: &Path, prefix: &str, depth: u32) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for item in read.flatten() {
            let id = format!("{prefix}{}", item.file_name().to_string_lossy());
            let path = item.path();
            // Followed through links: distributions link whole folders of entries (Nix profiles).
            if path.is_dir() {
                if depth < MAX_DEPTH {
                    self.folder(&path, &format!("{id}-"), depth + 1);
                }
                continue;
            }
            if !id.ends_with(".desktop") || !self.seen.insert(id) {
                continue;
            }
            // A regular file of sensible size only (a link to `/dev/zero` or a named pipe must not stop the scan).
            let Some(data) = super::read::read_regular(&path, desktop_entry::ENTRY_LIMIT) else { continue };
            if let Some(program) = program(&String::from_utf8_lossy(&data), &self.langs) {
                self.found.push(program);
            }
        }
    }
}

/// The program of one desktop entry, when it is meant for folders.
fn program(text: &str, langs: &[String]) -> Option<FolderProgram> {
    let entry: DesktopEntry = desktop_entry::parse(text, langs);
    let (exec, mut categories, mut mime, mut no_display) = (entry.exec?, "", "", false);
    let mut in_group = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        match line.split_once('=').filter(|_| in_group) {
            Some(("Categories", v)) => categories = v,
            Some(("MimeType", v)) => mime = v,
            Some(("NoDisplay", v)) => no_display = v == "true",
            _ => {}
        }
    }
    let wanted =
        mime.split(';').any(|m| m == "inode/directory") || categories.split(';').any(|c| CATEGORIES.contains(&c));
    // Programs inside a terminal (vim) and filemar itself are left out.
    if !wanted || entry.hidden || no_display || entry.terminal || exec.contains("filemar") || entry.name.is_empty() {
        return None;
    }
    let terminal = categories.split(';').any(|c| c == "TerminalEmulator");
    let (program, arguments) = arguments(&exec, terminal)?;
    Some(FolderProgram { name: entry.name, program, arguments })
}

/// The program and the argument line of an `Exec` value: `%f %F %u %U` become `{path}` (a file manager or editor
/// without one gets `{path}` added; a terminal opens in the folder by itself), other field codes are dropped.
fn arguments(exec: &str, terminal: bool) -> Option<(String, String)> {
    let mut parts = desktop_entry::split_exec(exec).into_iter();
    let program = parts.next()?;
    let mut args: Vec<String> = Vec::new();
    let mut has_path = false;
    for arg in parts {
        let mut out = String::with_capacity(arg.len());
        let mut chars = arg.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('f' | 'F' | 'u' | 'U') => {
                    out.push_str("{path}");
                    has_path = true;
                }
                Some('%') => out.push('%'),
                _ => {}
            }
        }
        if !out.is_empty() {
            args.push(if out.contains(char::is_whitespace) { format!("\"{out}\"") } else { out });
        }
    }
    if !has_path && !terminal {
        args.push("{path}".to_owned());
    }
    Some((program, args.join(" ")))
}
