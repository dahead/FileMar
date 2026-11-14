//! [`Host`]'s general actions of API 0.5: filemar's commands, searching, Properties and Open with, terminals,
//! favorites and the preview.

use super::info::owned;
use super::{Error, Host, ListRef, check, strs};
use crate::abi::elements;
use crate::abi::{self, FmCommandInfo, FmSearch, FmStatus, FmStr, FmStrList};
use std::ffi::c_void;

/// One of filemar's built-in commands; see [`crate::abi::FmCommandInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandInfo {
    /// What [`Host::run_command`] takes.
    pub id: String,
    pub title: String,
    /// In GPUI's keystroke notation; empty: none.
    pub shortcut: String,
    pub enabled: bool,
}

/// Where [`Search`] looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum SearchScope {
    /// Filter the shown folder by name.
    Folder = abi::SEARCH_FOLDER,
    /// Names in the folder and its subfolders.
    #[default]
    Subfolders = abi::SEARCH_SUBFOLDERS,
    /// Contents of the files in the folder and its subfolders.
    Contents = abi::SEARCH_CONTENTS,
}

/// A search; see [`crate::abi::FmSearch`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Search<'a> {
    pub list: ListRef<'a>,
    /// The folder to search; `None`: the list's folder.
    pub folder: Option<&'a str>,
    /// Empty: ends a search.
    pub query: &'a str,
    pub scope: SearchScope,
}

/// Where [`Host::open_terminal`] opens a terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum TerminalPlace {
    #[default]
    Tab = abi::TERMINAL_TAB,
    Panel = abi::TERMINAL_PANEL,
    /// The system's terminal application.
    External = abi::TERMINAL_EXTERNAL,
}

/// What [`Host::set_favorite`] changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum FavoriteKind {
    #[default]
    Folder = abi::FAVORITE_FOLDER,
    File = abi::FAVORITE_FILE,
    /// The navigation pane's Pinned section.
    Pinned = abi::FAVORITE_PINNED,
}

/// Where [`Host::show_preview`] shows a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum PreviewPlace {
    #[default]
    QuickLook = abi::PREVIEW_QUICK_LOOK,
    Pane = abi::PREVIEW_PANE,
}

impl Host {
    /// filemar's built-in commands. Blocks until filemar answered.
    pub fn commands(&self) -> Result<Vec<CommandInfo>, Error> {
        let mut out: Option<Vec<CommandInfo>> = None;
        // SAFETY: valid table; `out` outlives the call and is what `commands_sink` writes to.
        check(unsafe { (self.api.get_commands)(self.api.host, (&raw mut out).cast(), commands_sink) })?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// Runs one of filemar's commands ([`CommandInfo::id`]) in `window` (`None`: the window the user works in).
    /// Blocks.
    pub fn run_command(&self, window: Option<&str>, id: &str) -> Result<(), Error> {
        let window = FmStr::new(window.unwrap_or(""));
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.run_command)(self.api.host, window, FmStr::new(id)) })
    }

    /// Shows a folder in a list and searches it; read the results with [`Host::list`].
    pub fn start_search(&self, search: &Search<'_>) -> Result<(), Error> {
        let raw = FmSearch {
            size: size_of::<FmSearch>(),
            list: search.list.raw(),
            folder: FmStr::new(search.folder.unwrap_or("")),
            query: FmStr::new(search.query),
            scope: search.scope as u32,
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.start_search)(self.api.host, &raw) })
    }

    /// Opens the Properties dialog of `paths`.
    pub fn show_properties(&self, paths: &[&str]) -> Result<(), Error> {
        let paths = strs(paths);
        // SAFETY: valid table; `paths` and its strings live for the call.
        check(unsafe { (self.api.show_properties)(self.api.host, FmStrList::new(&paths)) })
    }

    /// Shows the "Open with" choice for a file: a real one, or a node whose type has the role of a file.
    pub fn open_with(&self, path: &str) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.open_with)(self.api.host, FmStr::new(path)) })
    }

    /// Opens a terminal in `folder` (`None`: the focused list's folder).
    pub fn open_terminal(&self, folder: Option<&str>, place: TerminalPlace) -> Result<(), Error> {
        // SAFETY: as `open_with`.
        check(unsafe { (self.api.open_terminal)(self.api.host, FmStr::new(folder.unwrap_or("")), place as u32) })
    }

    /// Types `text` into the active terminal of a tab (`"\r"` runs a line). Blocks.
    pub fn terminal_send(&self, list: &ListRef<'_>, text: &str) -> Result<(), Error> {
        let raw = list.raw();
        // SAFETY: valid table; `raw` and the strings live for the call.
        check(unsafe { (self.api.terminal_send)(self.api.host, &raw, FmStr::new(text)) })
    }

    /// Adds (`on`) or removes `path` as a favorite of the kind `kind`. Blocks.
    pub fn set_favorite(&self, path: &str, kind: FavoriteKind, on: bool) -> Result<(), Error> {
        // SAFETY: as `open_with`.
        check(unsafe { (self.api.set_favorite)(self.api.host, FmStr::new(path), kind as u32, u32::from(on)) })
    }

    /// Shows the preview of a file.
    pub fn show_preview(&self, path: &str, place: PreviewPlace) -> Result<(), Error> {
        // SAFETY: as `open_with`.
        check(unsafe { (self.api.show_preview)(self.api.host, FmStr::new(path), place as u32) })
    }
}

/// Copies commands into `*user` (an `Option<Vec<CommandInfo>>`).
pub(crate) unsafe extern "C" fn commands_sink(user: *mut c_void, commands: *const FmCommandInfo, count: usize) {
    // SAFETY: `user` is the caller's `Option<Vec<CommandInfo>>`; the host keeps the commands valid for the call.
    unsafe {
        let Some(commands) = elements(commands, count) else { return };
        let commands = commands
            .map(|c| CommandInfo {
                id: owned(c.id),
                title: owned(c.title),
                shortcut: owned(c.shortcut),
                enabled: c.enabled != 0,
            })
            .collect();
        *user.cast::<Option<Vec<CommandInfo>>>() = Some(commands);
    }
}
