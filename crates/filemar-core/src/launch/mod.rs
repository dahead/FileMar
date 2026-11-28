//! The command line in the style of explorer.exe, so filemar can stand in for Explorer: a folder, `/select,<item>`
//! ("Show in folder" of other programs), `/e,`, `/root,`, `/n`, `/separate`, `/idlist` (accepted, ignored),
//! `shell:Downloads` and other shell folders, `::{CLSID}` and `file:` URLs. What filemar cannot show (Control Panel,
//! Recycle Bin, …) is handed back to the system's file manager.
//!
//! [`parse`] reads the tokens, [`resolve`] turns them into a [`Target`] (the platform's lookups come in as
//! [`Lookup`]), and [`Target::to_forward`] / [`Target::from_forward`] carry a resolved target to the running instance,
//! so it never resolves relative paths against its own working folder or looks at the disk.

mod tokens;
mod url;

pub use tokens::{from_argv, from_raw, parse};
pub(crate) use url::{file_url_to_path, percent_decode};

use crate::copy_path::PathStyle;
use crate::place::{Place, PlaceKind, PlaceRules};
use std::path::{Path, PathBuf};

/// filemar's own switch: a new window instead of a tab in the running instance's window.
pub const NEW_WINDOW_SWITCH: &str = "--new-window";

/// filemar's switch for a restart: `--from-pid=<id>`, the process being replaced (it waits for that one to quit).
pub const FROM_PID_SWITCH: &str = "--from-pid";

/// Explorer's name for "This PC".
pub(crate) const THIS_PC_CLSID: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// Forwarded to the running instance: open a folder (`--open <folder> <name to select or "">`) or a file.
const FORWARD_FOLDER: &str = "--open";
const FORWARD_FILE: &str = "--open-file";

/// The tokens of a command line, not yet resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// The folder (or file, shell folder, URL) to show.
    pub path: Option<String>,
    /// The item to select (`/select,<item>`): its folder is shown with it selected.
    pub select: Option<String>,
    /// [`NEW_WINDOW_SWITCH`] was given.
    pub new_window: bool,
    /// Other `--switches`, lowercase (autostart, restart).
    pub switches: Vec<String>,
}

impl Args {
    pub fn has_switch(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }

    /// The process id of [`FROM_PID_SWITCH`].
    pub fn from_pid(&self) -> Option<u32> {
        self.switches.iter().find_map(|s| s.strip_prefix(FROM_PID_SWITCH)?.strip_prefix('=')?.parse().ok())
    }
}

/// What a command line asks filemar to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Nothing given.
    None,
    /// Show `folder` (open a tab or activate the tab showing it), with the item `select` selected.
    Folder { folder: PathBuf, select: Option<String> },
    /// A file: open it with its default application.
    File(PathBuf),
    /// filemar cannot show it: hand the unchanged command line to the system's file manager.
    HandOff,
}

/// What resolving needs from the platform and the disk.
pub struct Lookup<'a> {
    pub style: PathStyle,
    /// The path of a shell folder (`shell:Downloads`, `::{CLSID}`), `None` if it is not a file system folder.
    pub shell_folder: &'a dyn Fn(&str) -> Option<PathBuf>,
    /// Whether `path` is an existing file (not a folder).
    pub is_file: &'a dyn Fn(&Path) -> bool,
    /// How the system writes places (share lists).
    pub rules: &'a dyn PlaceRules,
}

/// Resolves the tokens: shell folders, `::{CLSID}` and URLs become paths, relative paths absolute.
pub fn resolve(args: &Args, lookup: &Lookup) -> Target {
    if let Some(select) = &args.select {
        let Some(item) = resolve_path(select, lookup) else { return Target::HandOff };
        return select_target(&item, lookup.rules);
    }
    let Some(path) = &args.path else { return Target::None };
    let Some(path) = resolve_path(path, lookup) else { return Target::HandOff };
    let kind = PlaceKind::of(&path, lookup.rules);
    if !kind.is_virtual() && !kind.is_remote() && (lookup.is_file)(&path) {
        Target::File(path)
    } else {
        Target::Folder { folder: path, select: None }
    }
}

/// The folder of `item` with `item` to select; a drive or file system root is selected in "This PC".
fn select_target(item: &Path, rules: &dyn PlaceRules) -> Target {
    let item = crate::paths::trim_trailing_separator(item);
    let Some(folder) = Place::parent_of(&item, true, rules) else {
        return Target::Folder { folder: item, select: None };
    };
    // Items of "This PC" are named by their whole root path; a share by its last part.
    let name = if PlaceKind::of(&folder, rules).is_this_pc() {
        Some(item.to_string_lossy().into_owned())
    } else {
        let text = item.to_string_lossy();
        let last = text.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or_default();
        (!last.is_empty()).then(|| last.to_owned())
    };
    Target::Folder { folder, select: name }
}

/// A path for `input`; `None` for a shell location that is no file system folder.
fn resolve_path(input: &str, lookup: &Lookup) -> Option<PathBuf> {
    if input.eq_ignore_ascii_case(THIS_PC_CLSID) || input.eq_ignore_ascii_case("shell:MyComputerFolder") {
        return Some(Place::this_pc().into_path());
    }
    if let Some(remote) = crate::remote::RemotePath::parse_str(input) {
        return Some(remote.to_path());
    }
    if let Some(path) = file_url_to_path(input, lookup.style) {
        return Some(absolute(Path::new(&path)));
    }
    if input.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("shell:")) || input.starts_with("::") {
        return (lookup.shell_folder)(input);
    }
    Some(absolute(Path::new(input)))
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() { path.to_path_buf() } else { std::path::absolute(path).unwrap_or_else(|_| path.into()) }
}

impl Target {
    /// The arguments that carry this target to the running instance (nothing for [`Target::None`] and
    /// [`Target::HandOff`] – a hand-off is done by the process that got it).
    pub fn to_forward(&self) -> Vec<String> {
        match self {
            Target::Folder { folder, select } => {
                let select = select.clone().unwrap_or_default();
                vec![FORWARD_FOLDER.to_owned(), folder.to_string_lossy().into_owned(), select]
            }
            Target::File(path) => vec![FORWARD_FILE.to_owned(), path.to_string_lossy().into_owned()],
            Target::None | Target::HandOff => Vec::new(),
        }
    }

    /// The target in arguments made by [`Target::to_forward`] (other arguments are skipped).
    pub fn from_forward(args: &[String]) -> Target {
        let Some(at) = args.iter().position(|a| a == FORWARD_FOLDER || a == FORWARD_FILE) else { return Target::None };
        let Some(path) = args.get(at + 1).map(PathBuf::from) else { return Target::None };
        if args[at] == FORWARD_FILE {
            return Target::File(path);
        }
        let select = args.get(at + 2).filter(|a| !a.is_empty()).cloned();
        Target::Folder { folder: path, select }
    }
}
