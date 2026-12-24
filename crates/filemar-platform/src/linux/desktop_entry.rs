//! Desktop entries (`*.desktop`): applications for a MIME type ("Open with", the first of them opens a file) and
//! starting them with a file. Sources: `mimeapps.list` (defaults, added and removed associations; also the desktop's
//! own `<desktop>-mimeapps.list`) and `applications/mimeinfo.cache`, read per type once and again only when one
//! of them changed.

use super::mime::{MimeDb, MimeType, UNKNOWN};
use super::xdg;
use crate::common::{ExecLine, FieldCode};
use crate::types::{AppInfo, AppStart, DesktopApp, DesktopId};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DesktopEntry {
    pub name: String,
    pub exec: Option<ExecLine<FieldCode>>,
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
            "Exec" => entry.exec = Some(ExecLine::parse(&unescape(value))),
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

/// A group of a `mimeapps.list` or `mimeinfo.cache` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListGroup {
    /// The default application of a type (`mimeapps.list`).
    Default,
    /// Applications the user added for a type.
    Added,
    /// Applications the user took away from a type.
    Removed,
    /// The types the installed applications name (`mimeinfo.cache`).
    Cache,
}

impl ListGroup {
    /// The group's header line.
    pub(super) fn header(self) -> &'static str {
        match self {
            ListGroup::Default => "[Default Applications]",
            ListGroup::Added => "[Added Associations]",
            ListGroup::Removed => "[Removed Associations]",
            ListGroup::Cache => "[MIME Cache]",
        }
    }
}

/// Entries of one group of a `mimeapps.list` / `mimeinfo.cache` file for `mime`.
pub(crate) fn list_entries(text: &str, group: ListGroup, mime: &MimeType) -> Vec<DesktopId> {
    let mut in_group = false;
    let mut result = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == group.header();
        } else if in_group
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == mime.as_str()
        {
            result.extend(value.split(';').filter_map(DesktopId::new));
        }
    }
    result
}

/// The file of a desktop file ID in the first data folder that has it. A file in a subfolder of `applications` has
/// the subfolder in its ID with `-` for `/` (`kde4-okular.desktop` is `applications/kde4/okular.desktop`).
fn find_desktop_file(id: &DesktopId) -> Option<PathBuf> {
    xdg::data_dirs().into_iter().find_map(|d| find_in(&d.join("applications"), id.as_str()))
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
    let mime = if name.is_empty() { &UNKNOWN } else { db.type_for_name(&name.to_string_lossy()) };
    apps_for_type(db, mime)
}

/// The applications of `mime`, from the cache while no list or `applications` folder changed since they were read.
fn apps_for_type(db: &MimeDb, mime: &MimeType) -> Vec<AppInfo> {
    static CACHE: Mutex<Option<AppsCache>> = Mutex::new(None);
    let sources = Sources::now();
    let Ok(mut cache) = CACHE.lock() else { return read_apps(db, mime, &sources) };
    let cache = match &mut *cache {
        Some(c) if c.stamp == sources.stamp => c,
        slot => slot.insert(AppsCache { stamp: sources.stamp.clone(), by_type: HashMap::new() }),
    };
    cache.by_type.entry(mime.clone()).or_insert_with(|| read_apps(db, mime, &sources)).clone()
}

/// The applications read per MIME type, valid while the sources keep their [`Stamp`].
struct AppsCache {
    stamp: Stamp,
    by_type: HashMap<MimeType, Vec<AppInfo>>,
}

/// The modification times of every file and folder the applications are read from (`None`: it does not exist), so a
/// changed default, a new association or an installed application reads them again.
#[derive(Clone, PartialEq, Eq)]
struct Stamp(Vec<Option<SystemTime>>);

/// Where the applications of a type come from, most important first: the `mimeapps.list` files (in each folder
/// the desktop's own, `<desktop>-mimeapps.list`, before the shared one) and the `applications` folders with their
/// `mimeinfo.cache`.
struct Sources {
    mime_lists: Vec<PathBuf>,
    app_dirs: Vec<PathBuf>,
    stamp: Stamp,
}

impl Sources {
    fn now() -> Sources {
        let app_dirs: Vec<PathBuf> = xdg::data_dirs().into_iter().map(|d| d.join("applications")).collect();
        let desktops = current_desktops();
        let mime_lists: Vec<PathBuf> = xdg::config_dirs()
            .into_iter()
            .chain(app_dirs.iter().cloned())
            .flat_map(|dir| {
                let own: Vec<PathBuf> = desktops.iter().map(|d| dir.join(format!("{d}-mimeapps.list"))).collect();
                own.into_iter().chain([dir.join("mimeapps.list")])
            })
            .collect();
        let watched =
            mime_lists.iter().chain(&app_dirs).cloned().chain(app_dirs.iter().map(|d| d.join("mimeinfo.cache")));
        let stamp = Stamp(watched.map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok()).collect());
        Sources { mime_lists, app_dirs, stamp }
    }
}

/// The desktops of `$XDG_CURRENT_DESKTOP` in lower case, as the `<desktop>-mimeapps.list` files are named.
fn current_desktops() -> Vec<String> {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    desktops.split(':').filter(|d| !d.is_empty()).map(str::to_ascii_lowercase).collect()
}

/// Reads the applications of `mime` and its parent types: per type the defaults, then the added associations,
/// then the installed applications naming it, without the removed ones (the order GLib's GIO uses); the first is
/// the default.
fn read_apps(db: &MimeDb, mime: &MimeType, sources: &Sources) -> Vec<AppInfo> {
    // The type and its parent types, breadth first.
    let mut types = vec![mime];
    let mut next = 0;
    while next < types.len() && types.len() < 16 {
        for parent in db.parents(types[next]) {
            if !types.contains(&parent) {
                types.push(parent);
            }
        }
        next += 1;
    }
    let mime_lists: Vec<String> = sources.mime_lists.iter().filter_map(|p| std::fs::read_to_string(p).ok()).collect();
    let caches: Vec<String> =
        sources.app_dirs.iter().filter_map(|d| std::fs::read_to_string(d.join("mimeinfo.cache")).ok()).collect();
    let mut ids: Vec<DesktopId> = Vec::new();
    let mut removed = HashSet::new();
    for &mime in &types {
        for list in &mime_lists {
            ids.extend(list_entries(list, ListGroup::Default, mime));
            removed.extend(list_entries(list, ListGroup::Removed, mime));
        }
        for list in &mime_lists {
            ids.extend(list_entries(list, ListGroup::Added, mime));
        }
        for cache in &caches {
            ids.extend(list_entries(cache, ListGroup::Cache, mime));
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
        let start = AppStart::Entry(DesktopApp { id, exec, icon: entry.icon, terminal: entry.terminal });
        apps.push(AppInfo { name: entry.name, is_default, start });
    }
    apps
}

/// Command line for starting `app`, called `name`, with `file`: field codes expanded (also inside an argument, `--file=%f`), the
/// file appended if the entry has none; an entry with `Terminal=true` runs inside `terminal` (the desktop's
/// terminal with its option for a command to run, [`super::terminal::run_prefix`]). A code inside a quoted command
/// string (`sh -c "convert %f out.png"`) expands shell-quoted, as in GLib, so a file name cannot add commands.
/// The arguments are built from bytes, so a file name that is no UTF-8 reaches the program unchanged.
pub(super) fn command_line(name: &str, app: &DesktopApp, file: &Path, terminal: Option<Vec<String>>) -> Vec<OsString> {
    let path = file.as_os_str().as_bytes();
    let uri = xdg::file_uri(file);
    let mut result: Vec<OsString> =
        if app.terminal { terminal.unwrap_or_default().into_iter().map(OsString::from).collect() } else { Vec::new() };
    for arg in app.exec.args() {
        if arg.is_only(FieldCode::Icon) {
            if let Some(icon) = &app.icon {
                result.extend(["--icon".into(), icon.into()]);
            }
            continue;
        }
        let value = |code| match code {
            FieldCode::File | FieldCode::Files => Some(Cow::Borrowed(path)),
            FieldCode::Url | FieldCode::Urls => Some(Cow::Borrowed(uri.as_bytes())),
            FieldCode::Name => Some(Cow::Borrowed(name.as_bytes())),
            // The icon only as an argument of its own.
            FieldCode::Icon => None,
        };
        result.extend(arg.expand(value).map(OsString::from_vec));
    }
    if !app.exec.uses(FieldCode::is_file) {
        result.push(file.as_os_str().to_owned());
    }
    result
}
