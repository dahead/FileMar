//! Programs that can open a folder, offered in the settings for "Open with ▸" on folders: the desktop entries of file
//! managers, terminals and editors, and every entry that handles folders (`inode/directory`).

use super::desktop_entry::{self, DesktopEntry};
use super::xdg;
use crate::FolderProgram;
use std::collections::HashSet;

/// Categories of desktop entries that make sense for a folder.
const CATEGORIES: [&str; 4] = ["FileManager", "TerminalEmulator", "TextEditor", "IDE"];

pub fn find() -> Vec<FolderProgram> {
    let langs = xdg::languages();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    // The user's own entries come first in the data folders and win over the system's of the same id.
    for dir in xdg::data_dirs().into_iter().map(|d| d.join("applications")) {
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        for file in read.flatten() {
            let id = file.file_name().to_string_lossy().into_owned();
            if !id.ends_with(".desktop") || !seen.insert(id) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(file.path()) else { continue };
            if let Some(program) = program(&text, &langs) {
                found.push(program);
            }
        }
    }
    found.sort_by_key(|p| p.name.to_lowercase());
    found.dedup_by(|a, b| a.name == b.name);
    found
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

#[cfg(test)]
mod tests {
    use super::arguments;

    #[test]
    fn field_codes_become_the_folder() {
        assert_eq!(arguments("dolphin %u", false), Some(("dolphin".into(), "{path}".into())));
        assert_eq!(arguments("code --new-window %F", false), Some(("code".into(), "--new-window {path}".into())));
    }

    #[test]
    fn a_terminal_opens_in_the_folder_without_an_argument() {
        assert_eq!(arguments("konsole", true), Some(("konsole".into(), String::new())));
        assert_eq!(arguments("thunar", false), Some(("thunar".into(), "{path}".into())));
    }
}
