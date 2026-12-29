//! Resolving a parsed command line into what filemar shows, and carrying the result to the running instance.

use super::args::{Args, Switch};
use super::copy::ProgramCopy;
use crate::address::{self, AddressRules};
use crate::copy_path::PathStyle;
use filemar_fs::path::{FileName, LocalPath, Place, PlaceRules};
use std::ffi::OsString;

/// The class id of Explorer's "This PC"; `::` before it is the folder's parsing name, which Explorer passes to the
/// program registered for it.
pub const THIS_PC_CLSID: &str = "{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// The markers of a [`Forwarded`] target: a folder or a file.
const FORWARD_FOLDER: &str = "--open";
const FORWARD_FILE: &str = "--open-file";

/// What a command line asks filemar to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Nothing given.
    None,
    /// Show `folder` (open a tab or activate the tab showing it), with the item `select` selected.
    Folder { folder: Place, select: Option<Selection> },
    /// A file: open it with its default application.
    File(LocalPath),
    /// filemar cannot show it: hand the unchanged command line to the system's file manager.
    HandOff,
}

/// The item to select in the folder a command line shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// An item of a folder, by its name.
    Name(FileName),
    /// A drive or file system root in "This PC", by its whole path.
    Root(LocalPath),
}

impl Selection {
    /// The name the item has in its folder's listing.
    pub fn into_os_string(self) -> OsString {
        match self {
            Selection::Name(name) => OsString::from(name.as_str()),
            Selection::Root(path) => path.into_path_buf().into_os_string(),
        }
    }

    /// The selection written `text` in a forwarded target of `folder`; `None` for the empty text.
    fn parse(folder: &Place, text: &str) -> Option<Selection> {
        match folder {
            Place::ThisPc if !text.is_empty() => Some(Selection::Root(LocalPath::stored(text))),
            _ => FileName::new(text).map(Selection::Name),
        }
    }
}

impl std::fmt::Display for Selection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Selection::Name(name) => name.fmt(f),
            Selection::Root(path) => f.write_str(&path.to_string_lossy()),
        }
    }
}

/// What resolving a command line needs from the platform and the disk (a port: the app implements it).
pub trait LaunchLookup {
    /// How the system writes paths (`file:` URLs).
    fn style(&self) -> PathStyle;
    /// The folder a shell location names (`shell:Downloads`, `::{CLSID}`), `None` if it is not a file system
    /// folder.
    fn shell_folder(&self, name: &str) -> Option<LocalPath>;
    /// Whether `path` is an existing file (not a folder).
    fn is_file(&self, path: &LocalPath) -> bool;
    /// Whether the folder `path` is shown to the user as one file (a macOS package).
    fn is_package(&self, path: &LocalPath) -> bool;
    /// How the system writes places (share lists).
    fn rules(&self) -> &dyn PlaceRules;
}

/// Resolves the tokens: shell folders, `::{CLSID}` and URLs become places, relative paths lie in the working folder.
pub fn resolve(args: &Args, lookup: &dyn LaunchLookup) -> Target {
    if let Some(select) = &args.select {
        let Some(item) = resolve_place(select, lookup) else { return Target::HandOff };
        return select_target(item);
    }
    let Some(input) = &args.path else { return Target::None };
    let Some(place) = resolve_place(input, lookup) else { return Target::HandOff };
    match place {
        Place::Folder(path) if lookup.is_file(&path) => Target::File(path),
        // An archive file itself opens with its application.
        Place::Archive(at) if at.inner.is_root() && lookup.is_file(&at.file) => Target::File(at.file),
        place => Target::Folder { folder: place, select: None },
    }
}

/// What the system asks the running filemar to show at `url` (macOS: a folder opened with it, an item another program
/// shows in the file manager): a folder is opened. A file is selected in its folder and never opened, as filemar is
/// no application for files; so is a package. `None` when the URL names no place.
pub fn resolve_shown(url: &str, lookup: &dyn LaunchLookup) -> Option<Target> {
    let place = resolve_place(url, lookup)?;
    let is_item = match &place {
        Place::Folder(path) => lookup.is_file(path) || lookup.is_package(path),
        Place::Archive(at) => at.inner.is_root() && lookup.is_file(&at.file),
        _ => false,
    };
    Some(if is_item { select_target(place) } else { Target::Folder { folder: place, select: None } })
}

/// The folder of `item` with `item` to select; a drive or file system root is selected in "This PC".
fn select_target(item: Place) -> Target {
    let Some(folder) = item.parent(true) else { return Target::Folder { folder: item, select: None } };
    let select = match (&folder, &item) {
        // Items of "This PC" are named by their whole root path.
        (Place::ThisPc, Place::Folder(root)) => Some(Selection::Root(root.clone())),
        _ => item_name(&item).map(Selection::Name),
    };
    Target::Folder { folder, select }
}

/// The name `item` has in its folder; a share by its last part.
fn item_name(item: &Place) -> Option<FileName> {
    match item {
        Place::Folder(path) => FileName::new(&filemar_fs::path::name_of(path)),
        Place::Archive(at) => match at.inner.name() {
            Some(name) => FileName::new(name),
            None => FileName::new(&filemar_fs::path::name_of(&at.file)),
        },
        Place::Remote(at) => FileName::new(at.name()),
        Place::ThisPc
        | Place::Trash
        | Place::Jobs
        | Place::Shares(_)
        | Place::Tag(_)
        | Place::SavedSearch(_)
        | Place::Compare(_) => None,
    }
}

/// The place `input` names, a relative path in the working folder; `None` for a shell location that is no file system
/// folder and for text that names no place.
fn resolve_place(input: &str, lookup: &dyn LaunchLookup) -> Option<Place> {
    let this_pc = input.strip_prefix("::").is_some_and(|clsid| clsid.eq_ignore_ascii_case(THIS_PC_CLSID));
    if this_pc || input.eq_ignore_ascii_case("shell:MyComputerFolder") {
        return Some(Place::ThisPc);
    }
    if input.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("shell:")) || input.starts_with("::") {
        return lookup.shell_folder(input).map(Place::Folder);
    }
    let working = std::env::current_dir().ok().map(|dir| Place::Folder(LocalPath::from_system(dir)));
    let home = std::env::home_dir();
    let rules = AddressRules { home: home.as_deref(), this_pc: &[], style: lookup.style(), places: lookup.rules() };
    address::place_of(input, working.as_ref(), &rules).ok()
}

/// What a later instance hands to the running one (single instance): the target, already resolved, so the running
/// instance never resolves relative paths against its own working folder or looks at the disk, and the switches.
///
/// On the wire it is a list of arguments: `--open <folder> <name to select or "">` or `--open-file <file>`, then the
/// switches, [`Switch::NewWindow`] last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forwarded {
    pub target: Target,
    pub switches: Vec<Switch>,
}

impl Forwarded {
    /// Whether the target opens in a new window.
    pub fn new_window(&self) -> bool {
        self.switches.contains(&Switch::NewWindow)
    }

    /// The copy of filemar that sent the message, where it said so.
    pub fn from_copy(&self) -> Option<&ProgramCopy> {
        self.switches.iter().find_map(|switch| match switch {
            Switch::FromCopy(copy) => Some(copy),
            Switch::NewWindow
            | Switch::FromPid(_)
            | Switch::Autostart
            | Switch::Restart
            | Switch::Version
            | Switch::Other(_) => None,
        })
    }

    /// What the message asks for as a command line of a filemar that is started: the folder or file, and
    /// [`Switch::NewWindow`]. The item to select is left out.
    pub fn to_command_line(&self) -> Vec<String> {
        let target = match &self.target {
            Target::Folder { folder, .. } => Some(folder.to_path().to_string_lossy().into_owned()),
            Target::File(path) => Some(path.to_string_lossy().into_owned()),
            Target::None | Target::HandOff => None,
        };
        let new_window = self.new_window().then(|| Switch::NewWindow.to_string());
        target.into_iter().chain(new_window).collect()
    }

    /// The arguments that carry the message (a hand-off is done by the process that got it, so
    /// [`Target::HandOff`] carries no target, like [`Target::None`]).
    pub fn to_args(&self) -> Vec<String> {
        let mut args = match &self.target {
            Target::Folder { folder, select } => {
                let select = select.as_ref().map(Selection::to_string).unwrap_or_default();
                vec![FORWARD_FOLDER.to_owned(), folder.to_string(), select]
            }
            Target::File(path) => vec![FORWARD_FILE.to_owned(), path.to_string_lossy().into_owned()],
            Target::None | Target::HandOff => Vec::new(),
        };
        let (new_window, others): (Vec<&Switch>, Vec<&Switch>) =
            self.switches.iter().partition(|s| **s == Switch::NewWindow);
        args.extend(others.into_iter().chain(new_window.into_iter().take(1)).map(Switch::to_string));
        args
    }

    /// The message in arguments made by [`Forwarded::to_args`].
    pub fn from_args(args: &[String]) -> Forwarded {
        let (target, rest) = match args.first().map(String::as_str) {
            Some(FORWARD_FILE) if args.len() > 1 => (Target::File(LocalPath::stored(&args[1])), &args[2..]),
            Some(FORWARD_FOLDER) if args.len() > 2 => match args[1].parse::<Place>() {
                Ok(folder) => {
                    let select = Selection::parse(&folder, &args[2]);
                    (Target::Folder { folder, select }, &args[3..])
                }
                Err(_) => (Target::None, &args[3..]),
            },
            _ => (Target::None, args),
        };
        Forwarded { target, switches: rest.iter().filter_map(|a| Switch::parse(a)).collect() }
    }
}
