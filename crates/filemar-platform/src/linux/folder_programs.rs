//! Programs that can open a folder, offered in the settings for "Open with ▸" on folders: the desktop entries of file
//! managers, terminals and editors, and every entry that handles folders (`inode/directory`).

use super::desktop_entry::{self, DesktopEntry};
use super::mime::DIRECTORY;
use super::xdg;
use crate::common::{ExecLine, ExecPiece, FieldCode};
use filemar_core::folder_apps::FolderApp;
use filemar_core::program::{Arg, ArgTemplate, Piece, Placeholder, Program};
use std::collections::HashSet;
use std::path::Path;

/// Categories of desktop entries that make sense for a folder.
const CATEGORIES: [&str; 4] = ["FileManager", "TerminalEmulator", "TextEditor", "IDE"];

pub(super) fn find() -> Vec<FolderApp> {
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
    found: Vec<FolderApp>,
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
            let Some(data) = crate::unix::read::read_regular(&path, desktop_entry::ENTRY_LIMIT) else { continue };
            if let Some(program) = program(&String::from_utf8_lossy(&data), &self.langs) {
                self.found.push(program);
            }
        }
    }
}

/// The program of one desktop entry, when it is meant for folders.
fn program(text: &str, langs: &[String]) -> Option<FolderApp> {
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
        mime.split(';').any(|m| m == DIRECTORY.as_str()) || categories.split(';').any(|c| CATEGORIES.contains(&c));
    let is_filemar =
        exec.args().iter().flat_map(|a| a.pieces()).any(|p| matches!(p, ExecPiece::Text(t) if t.contains("filemar")));
    // Programs inside a terminal (vim) and filemar itself are left out.
    if !wanted || entry.hidden || no_display || entry.terminal || is_filemar || entry.name.is_empty() {
        return None;
    }
    let terminal = categories.split(';').any(|c| c == "TerminalEmulator");
    let (program, args) = call(&exec, terminal)?;
    Some(FolderApp::new(entry.name, Some(program), args))
}

/// The program and the arguments of an `Exec` value: the file codes become the folder ([`Placeholder::Path`]; a file
/// manager or editor without one gets it added, a terminal opens in the folder by itself), the other codes are
/// dropped.
fn call(exec: &ExecLine<FieldCode>, terminal: bool) -> Option<(Program, ArgTemplate)> {
    let program = Program::new(&exec.program()?)?;
    let mut args: Vec<Arg> = Vec::new();
    for arg in &exec.args()[1..] {
        let pieces = arg.pieces().iter().filter_map(|piece| match piece {
            ExecPiece::Text(text) => Some(Piece::Text(text.clone())),
            ExecPiece::Code { code, .. } if code.is_file() => Some(Piece::Placeholder(Placeholder::Path)),
            ExecPiece::Code { .. } => None,
        });
        let arg: Arg = pieces.collect();
        if !arg.is_empty() {
            args.push(arg);
        }
    }
    if !exec.uses(FieldCode::is_file) && !terminal {
        args.push(Placeholder::Path.into());
    }
    Some((program, args.into_iter().collect()))
}
