//! Where a typed or pasted address leads: read into a place by core's address parser with this system's rules,
//! then found out on a worker before the tab goes anywhere: a folder, a file (its folder is shown with it selected)
//! or nothing, in which case the address bar stays open and says why, so a mistyped or mangled path never changes the
//! tab.

use filemar_core::address::{self, Address, AddressProblem, AddressRules};
use filemar_core::copy_path::PathStyle;
use filemar_fs::path::ItemLocation;
use filemar_fs::path::{LocalPath, Place, RemotePath};
use filemar_fs::transfer::IoFailure;
use filemar_i18n::{t, tf};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::Path;

/// What an address leads to.
#[derive(Clone, Debug)]
pub(crate) enum Target {
    Folder(Place),
    File {
        folder: Place,
        name: OsString,
        path: ItemLocation,
    },
    /// Nothing there, and why.
    Missing(Nowhere),
}

/// Why an address leads nowhere; worded with its text under the address bar ([`missing_note`]).
#[derive(Clone, Debug)]
pub(crate) enum Nowhere {
    /// The text names no place.
    Unnamed(AddressProblem),
    /// Nothing is at the place.
    NotFound,
    /// The name is no valid name on this system.
    Invalid,
    /// The system refused it for another reason.
    Unusable(IoFailure),
}

impl Nowhere {
    fn of(e: std::io::Error) -> Nowhere {
        match e.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory => Nowhere::NotFound,
            ErrorKind::InvalidFilename | ErrorKind::InvalidInput => Nowhere::Invalid,
            _ => Nowhere::Unusable(e.into()),
        }
    }

    /// The message for the address `text` that leads nowhere for this reason.
    fn describe(&self, text: &str) -> String {
        match self {
            Nowhere::Unnamed(problem) => problem_text(text, *problem),
            Nowhere::NotFound => tf!("nav.path_not_found", text),
            Nowhere::Invalid => tf!("nav.path_invalid", text),
            Nowhere::Unusable(e) => tf!("nav.path_unusable", text, e),
        }
    }
}

/// The place `text` leads to from `folder`, the shown place (`None` where a relative path means nothing, as in the
/// command palette). No I/O.
pub(crate) fn place(text: &str, folder: Option<&Place>) -> Result<Place, AddressProblem> {
    with_rules(|rules| address::place_of(text, folder, rules))
}

/// The text names a place of its own rather than continuing the field's text (a pasted `C:\x`, `~`, `sftp://…`).
pub(crate) fn starts_new_place(text: &str) -> bool {
    match with_rules(|rules| Address::parse(text, rules)) {
        Ok(address) => address.starts_new_place(),
        Err(AddressProblem::Empty) => false,
        Err(AddressProblem::NoHome | AddressProblem::NoFolder | AddressProblem::Place(_)) => true,
    }
}

/// This system's rules for addresses: the home folder, "This PC" in English and in the shown language, the learned
/// real folders named like archives.
fn with_rules<R>(read: impl FnOnce(&AddressRules) -> R) -> R {
    let home = std::env::home_dir();
    let this_pc = ["This PC", t("common.this_pc")];
    let places = crate::archive::LearnedFolders;
    read(&AddressRules { home: home.as_deref(), this_pc: &this_pc, style: PathStyle::native(), places: &places })
}

/// The address bar's message for `text`, which names no place for `problem`.
pub(crate) fn problem_text(text: &str, problem: AddressProblem) -> String {
    match problem {
        AddressProblem::Empty => tf!("nav.path_not_found", text),
        AddressProblem::NoHome => t("nav.no_home_folder").to_owned(),
        AddressProblem::NoFolder => tf!("nav.path_needs_folder", text),
        AddressProblem::Place(_) => tf!("nav.path_invalid", text),
    }
}

/// Where `place` leads. Blocking (the place may be on a slow drive or a server): call it from a worker.
pub(crate) fn probe(place: Place) -> Target {
    match place {
        Place::Folder(path) => probe_local(path),
        // The archive file itself, typed: selected and opened like any file.
        Place::Archive(at) if at.inner.is_root() => match std::fs::metadata(&at.file) {
            Ok(meta) if meta.is_file() => local(at.file, false),
            _ => Target::Folder(Place::Archive(at)),
        },
        // A folder inside an archive (`backup.zip/docs`) is not on the disk; the list reads it from the archive.
        Place::Archive(_) => Target::Folder(place),
        Place::Remote(remote) => probe_remote(remote),
        Place::ThisPc
        | Place::Trash
        | Place::Jobs
        | Place::Shares(_)
        | Place::Tag(_)
        | Place::SavedSearch(_)
        | Place::Compare(_) => Target::Folder(place),
    }
}

fn probe_local(path: LocalPath) -> Target {
    match std::fs::metadata(&path) {
        Ok(meta) => local(path, meta.is_dir()),
        // The folder itself says what is wrong when the list reads it.
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Target::Folder(Place::Folder(path)),
        Err(e) => {
            let text = path.to_string_lossy();
            // `src/main.rs:42:7` from a compiler or grep: the file without the position.
            let short =
                filemar_core::address::strip_position(&text).and_then(|s| crate::archive::local_path(Path::new(s)));
            if let Some(short) = short
                && let Ok(meta) = std::fs::metadata(&short)
            {
                return local(short, meta.is_dir());
            }
            Target::Missing(Nowhere::of(e))
        }
    }
}

fn local(path: LocalPath, is_dir: bool) -> Target {
    let parts = (!is_dir).then(|| Some((path.folder()?, path.file_name()?.to_os_string())));
    match parts.flatten() {
        Some((folder, name)) => Target::File { folder: Place::Folder(folder), name, path: ItemLocation::Local(path) },
        None => Target::Folder(Place::Folder(path)),
    }
}

fn probe_remote(remote: RemotePath) -> Target {
    use filemar_fs::server::RemoteHub as _;
    // Not connected (a password is missing): the list asks for the login when it reads the folder.
    let Ok(fs) = filemar_remote::hub().connect(&remote.server) else { return Target::Folder(Place::Remote(remote)) };
    match fs.stat(&remote.path) {
        Ok(meta) if !meta.is_dir() => match remote.parent() {
            Some(parent) => {
                let name = remote.name().into();
                Target::File { folder: Place::Remote(parent), name, path: ItemLocation::Remote(remote) }
            }
            None => Target::Folder(Place::Remote(remote)),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Target::Missing(Nowhere::of(e)),
        _ => Target::Folder(Place::Remote(remote)),
    }
}

/// The lines under the address bar for addresses (their text) that lead nowhere: up to three messages, then how many
/// more.
pub(crate) fn missing_note(missing: &[(String, Nowhere)]) -> Vec<String> {
    let mut lines: Vec<String> = missing.iter().take(3).map(|(text, why)| why.describe(text)).collect();
    if missing.len() > 3 {
        lines.push(filemar_i18n::tn!("nav.more_paths_not_found", missing.len() - 3));
    }
    lines
}
