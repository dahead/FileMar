//! Desktop entries (`*.desktop`): applications for a MIME type ("Open with") and starting them with a file.
//! Sources: `mimeapps.list` (defaults, added and removed associations) and `applications/mimeinfo.cache`.

use super::mime::MimeDb;
use super::xdg;
use crate::types::AppInfo;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DesktopEntry {
    pub name: String,
    pub exec: Option<String>,
    pub icon: Option<String>,
    /// `Hidden=true`: the entry counts as deleted. (`NoDisplay` only keeps it out of menus; "Open with" lists it.)
    pub hidden: bool,
    pub terminal: bool,
}

/// Largest desktop entry read (real ones are a few KB, with all their translations far below it).
pub(super) const ENTRY_LIMIT: u64 = 256 * 1024;

impl DesktopEntry {
    pub(super) fn load(path: &Path) -> Option<DesktopEntry> {
        // Any listed `*.desktop` item gets here: a regular file of sensible size only.
        let data = super::read::read_regular(path, ENTRY_LIMIT)?;
        Some(parse(&String::from_utf8_lossy(&data), &xdg::languages()))
    }
}

/// Parses the `[Desktop Entry]` group, preferring `Name[<lang>]` over `Name`.
pub(super) fn parse(text: &str, langs: &[String]) -> DesktopEntry {
    let mut entry = DesktopEntry::default();
    let mut in_group = false;
    // How far down `langs` the name found so far is (`langs.len()` for the plain `Name`).
    let mut name_rank: Option<usize> = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_group) else { continue };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Exec" => entry.exec = Some(unescape(value)),
            "Icon" => entry.icon = Some(unescape(value)).filter(|v| !v.is_empty()),
            "Hidden" => entry.hidden = value == "true",
            "Terminal" => entry.terminal = value == "true",
            "Name" if name_rank.is_none() => {
                entry.name = unescape(value);
                name_rank = Some(langs.len());
            }
            _ => {
                let lang = key.strip_prefix("Name[").and_then(|k| k.strip_suffix(']'));
                if let Some(rank) = lang.and_then(|l| langs.iter().position(|want| want == l))
                    && name_rank.is_none_or(|found| rank < found)
                {
                    entry.name = unescape(value);
                    name_rank = Some(rank);
                }
            }
        }
    }
    entry
}

/// A string value with its escapes undone (`\s`, `\n`, `\t`, `\r`, `\\`); any other backslash stays, so the
/// quoting rules of an `Exec` value (`\"`, `` \` ``, `\$`) still apply to the result.
pub(super) fn unescape(value: &str) -> String {
    if !value.contains('\\') {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// `arg` as one argument of an `Exec` value written into a desktop file: in double quotes when it holds a character
/// the specification reserves (backslash, double quote, backtick and dollar escaped inside), every `%` as `%%` so it
/// is no field code, and then the string escapes of the value (`\\`, `\n`, `\t`, `\r`) that [`parse`] undoes.
pub(super) fn exec_arg(arg: &str) -> String {
    const RESERVED: &str = " \t\n\r\"'\\><~|&;$*?#()`";
    let mut word = String::with_capacity(arg.len() + 2);
    if arg.is_empty() || arg.chars().any(|c| RESERVED.contains(c)) {
        word.push('"');
        for c in arg.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                word.push('\\');
            }
            word.push(c);
        }
        word.push('"');
    } else {
        word.push_str(arg);
    }
    let mut out = String::with_capacity(word.len() + 4);
    for c in word.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out
}

/// Entries of one group of a `mimeapps.list` / `mimeinfo.cache` file for `mime`.
pub(crate) fn list_entries(text: &str, group: &str, mime: &str) -> Vec<String> {
    let mut in_group = false;
    let mut result = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == group;
        } else if in_group
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == mime
        {
            result.extend(value.split(';').map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned));
        }
    }
    result
}

/// The file of a desktop file ID in the first data folder that has it. A file in a subfolder of `applications` has
/// the subfolder in its ID with `-` for `/` (`kde4-okular.desktop` is `applications/kde4/okular.desktop`).
fn find_desktop_file(id: &str) -> Option<PathBuf> {
    xdg::data_dirs().into_iter().find_map(|d| find_in(&d.join("applications"), id))
}

/// `id` below `dir`: the file itself, or each `-` read as a subfolder that exists (`a-b-c.desktop` may be
/// `a/b-c.desktop` or `a/b/c.desktop`).
fn find_in(dir: &Path, id: &str) -> Option<PathBuf> {
    let file = dir.join(id);
    if file.is_file() {
        return Some(file);
    }
    id.match_indices('-').find_map(|(at, _)| {
        let sub = dir.join(&id[..at]);
        sub.is_dir().then(|| find_in(&sub, &id[at + 1..])).flatten()
    })
}

/// Applications for the local file `path` (its type from its name, else from its content): the default first, then
/// the other associations of its type and parent types.
pub(super) fn apps_for(path: &Path) -> Vec<AppInfo> {
    let db = MimeDb::get();
    apps_for_type(db, db.type_for_path(path))
}

/// Applications for a file known by its name only, like [`apps_for`] without reading anything of the file.
pub(super) fn apps_for_name(name: &OsStr) -> Vec<AppInfo> {
    let db = MimeDb::get();
    let mime = if name.is_empty() { super::mime::UNKNOWN } else { db.type_for_name(&name.to_string_lossy()) };
    apps_for_type(db, mime)
}

fn apps_for_type(db: &MimeDb, mime: &str) -> Vec<AppInfo> {
    // The type and its parent types, breadth first.
    let mut types = vec![mime.to_owned()];
    let mut next = 0;
    while next < types.len() && types.len() < 16 {
        let parents: Vec<String> = db.parents(&types[next]).into_iter().map(str::to_owned).collect();
        for parent in parents {
            if !types.contains(&parent) {
                types.push(parent);
            }
        }
        next += 1;
    }
    let mime_lists: Vec<String> = xdg::config_dirs()
        .into_iter()
        .chain(xdg::data_dirs().into_iter().map(|d| d.join("applications")))
        .filter_map(|d| std::fs::read_to_string(d.join("mimeapps.list")).ok())
        .collect();
    let caches: Vec<String> = xdg::data_dirs()
        .into_iter()
        .filter_map(|d| std::fs::read_to_string(d.join("applications/mimeinfo.cache")).ok())
        .collect();
    let mut ids: Vec<String> = Vec::new();
    let mut removed = HashSet::new();
    for mime in &types {
        for list in &mime_lists {
            ids.extend(list_entries(list, "[Default Applications]", mime));
            removed.extend(list_entries(list, "[Removed Associations]", mime));
        }
        for list in &mime_lists {
            ids.extend(list_entries(list, "[Added Associations]", mime));
        }
        for cache in &caches {
            ids.extend(list_entries(cache, "[MIME Cache]", mime));
        }
    }
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for id in ids {
        if removed.contains(&id) || !seen.insert(id.clone()) {
            continue;
        }
        let Some(entry) = find_desktop_file(&id).and_then(|p| DesktopEntry::load(&p)) else { continue };
        let (Some(exec), false) = (entry.exec, entry.hidden) else { continue };
        let is_default = apps.is_empty();
        apps.push(AppInfo { id, name: entry.name, exec, icon: entry.icon, is_default, terminal: entry.terminal });
    }
    apps
}

/// Splits an `Exec` value into arguments (double quotes with `\"`, `\\`, `` \` ``, `\$` escapes).
pub(crate) fn split_exec(exec: &str) -> Vec<String> {
    split_marked(exec).into_iter().map(|arg| arg.text).collect()
}

/// One argument of an `Exec` value, with the byte offsets of the `%` signs that stood inside a quoted string with
/// more in it than the field code (`sh -c "convert %f out.png"`): such a string is a command line for another
/// program, so what the code expands to must be quoted for a shell there.
pub(super) struct ExecArg {
    pub(super) text: String,
    pub(super) quoted_codes: Vec<usize>,
}

pub(super) fn split_marked(exec: &str) -> Vec<ExecArg> {
    let mut args = Vec::new();
    let mut current = ExecArg { text: String::new(), quoted_codes: Vec::new() };
    let (mut quoted, mut has_arg) = (false, false);
    // Where the open quoted string starts in `current.text`, and how many marks it had before.
    let (mut segment_start, mut segment_marks) = (0, 0);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if quoted {
                    // `"%f"`: the quotes only keep the code one argument, no other program parses it.
                    let segment = &current.text[segment_start..];
                    if segment.len() == 2 && segment.starts_with('%') {
                        current.quoted_codes.truncate(segment_marks);
                    }
                } else {
                    (segment_start, segment_marks) = (current.text.len(), current.quoted_codes.len());
                }
                quoted = !quoted;
                has_arg = true;
            }
            '\\' if quoted => current.text.extend(chars.next()),
            ' ' | '\t' if !quoted => {
                if has_arg {
                    args.push(std::mem::replace(
                        &mut current,
                        ExecArg { text: String::new(), quoted_codes: Vec::new() },
                    ));
                    has_arg = false;
                }
            }
            _ => {
                if c == '%' && quoted {
                    current.quoted_codes.push(current.text.len());
                }
                current.text.push(c);
                has_arg = true;
            }
        }
    }
    if has_arg {
        args.push(current);
    }
    args
}

/// `value` as one word for a POSIX shell: in single quotes, a `'` as `'\''` (GLib's `g_shell_quote`).
pub(super) fn shell_quote(out: &mut Vec<u8>, value: &[u8]) {
    out.push(b'\'');
    for &b in value {
        match b {
            b'\'' => out.extend_from_slice(br"'\''"),
            b => out.push(b),
        }
    }
    out.push(b'\'');
}

/// Command line for starting `app` with `file`: field codes expanded (also inside an argument, `--file=%f`), the
/// file appended if the entry has none; an entry with `Terminal=true` runs inside `terminal` (the desktop's
/// terminal with its option for a command to run, [`super::terminal::run_prefix`]). A code inside a quoted command
/// string (`sh -c "convert %f out.png"`) expands shell-quoted, as in GLib, so a file name cannot add commands.
/// The arguments are built from bytes, so a file name that is no UTF-8 reaches the program unchanged.
pub(super) fn command_line(app: &AppInfo, file: &Path, terminal: Option<Vec<String>>) -> Vec<OsString> {
    let path = file.as_os_str().as_bytes();
    let uri = xdg::file_uri(file);
    let mut used_file = false;
    let mut result: Vec<OsString> =
        if app.terminal { terminal.unwrap_or_default().into_iter().map(OsString::from).collect() } else { Vec::new() };
    for ExecArg { text: arg, quoted_codes } in split_marked(&app.exec) {
        match arg.as_str() {
            "%i" if quoted_codes.is_empty() => {
                if let Some(icon) = &app.icon {
                    result.extend(["--icon".into(), icon.into()]);
                }
            }
            _ => {
                let mut out: Vec<u8> = Vec::with_capacity(arg.len());
                let mut chars = arg.char_indices();
                while let Some((at, c)) = chars.next() {
                    if c != '%' {
                        let mut buf = [0; 4];
                        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        continue;
                    }
                    let push = |out: &mut Vec<u8>, value: &[u8]| {
                        if quoted_codes.contains(&at) {
                            shell_quote(out, value);
                        } else {
                            out.extend_from_slice(value);
                        }
                    };
                    match chars.next().map(|(_, code)| code) {
                        Some('f' | 'F') => {
                            push(&mut out, path);
                            used_file = true;
                        }
                        Some('u' | 'U') => {
                            push(&mut out, uri.as_bytes());
                            used_file = true;
                        }
                        Some('c') => push(&mut out, app.name.as_bytes()),
                        Some('%') => out.push(b'%'),
                        // Deprecated and unknown codes are dropped.
                        _ => {}
                    }
                }
                // A field code of its own that expands to nothing (`%k`) is no argument at all.
                if !out.is_empty() || !arg.starts_with('%') {
                    result.push(OsString::from_vec(out));
                }
            }
        }
    }
    if !used_file {
        result.push(file.as_os_str().to_owned());
    }
    result
}
