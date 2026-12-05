//! Resolving a parsed command line into what filemar shows, and carrying the result to the running instance.

use super::args::Args;
use crate::address::{self, AddressRules};
use crate::copy_path::PathStyle;
use filemar_fs::path::{LocalPath, Place, PlaceRules};

/// Explorer's name for "This PC".
const THIS_PC_CLSID: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// Forwarded to the running instance: open a folder (`--open <folder> <name to select or "">`) or a file.
const FORWARD_FOLDER: &str = "--open";
const FORWARD_FILE: &str = "--open-file";

/// What a command line asks filemar to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Nothing given.
    None,
    /// Show `folder` (open a tab or activate the tab showing it), with the item `select` selected.
    Folder { folder: Place, select: Option<String> },
    /// A file: open it with its default application.
    File(LocalPath),
    /// filemar cannot show it: hand the unchanged command line to the system's file manager.
    HandOff,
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

/// The folder of `item` with `item` to select; a drive or file system root is selected in "This PC".
fn select_target(item: Place) -> Target {
    let Some(folder) = item.parent(true) else { return Target::Folder { folder: item, select: None } };
    let select = match (&folder, &item) {
        // Items of "This PC" are named by their whole root path.
        (Place::ThisPc, Place::Folder(root)) => Some(root.to_string_lossy().into_owned()),
        _ => item_name(&item),
    };
    Target::Folder { folder, select }
}

/// The name `item` has in its folder; a share by its last part.
fn item_name(item: &Place) -> Option<String> {
    match item {
        Place::Folder(path) => Some(filemar_fs::path::name_of(path).into_owned()),
        Place::Archive(at) => match at.inner.name() {
            Some(name) => Some(name.to_owned()),
            None => Some(filemar_fs::path::name_of(&at.file).into_owned()),
        },
        Place::Remote(at) => Some(at.name().to_owned()),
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
    if input.eq_ignore_ascii_case(THIS_PC_CLSID) || input.eq_ignore_ascii_case("shell:MyComputerFolder") {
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

impl Target {
    /// The arguments that carry this target to the running instance (nothing for [`Target::None`] and
    /// [`Target::HandOff`] – a hand-off is done by the process that got it).
    pub fn to_forward(&self) -> Vec<String> {
        match self {
            Target::Folder { folder, select } => {
                let select = select.clone().unwrap_or_default();
                vec![FORWARD_FOLDER.to_owned(), folder.to_string(), select]
            }
            Target::File(path) => vec![FORWARD_FILE.to_owned(), path.to_string_lossy().into_owned()],
            Target::None | Target::HandOff => Vec::new(),
        }
    }

    /// The target in arguments made by [`Target::to_forward`] (other arguments are skipped).
    pub fn from_forward(args: &[String]) -> Target {
        let Some(at) = args.iter().position(|a| a == FORWARD_FOLDER || a == FORWARD_FILE) else { return Target::None };
        let Some(text) = args.get(at + 1) else { return Target::None };
        if args[at] == FORWARD_FILE {
            return Target::File(LocalPath::stored(text));
        }
        let Ok(folder) = text.parse() else { return Target::None };
        let select = args.get(at + 2).filter(|a| !a.is_empty()).cloned();
        Target::Folder { folder, select }
    }
}
