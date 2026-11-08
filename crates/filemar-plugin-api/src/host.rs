//! The safe wrapper around [`FmHostApi`]: what a Rust plugin can ask of filemar.

use crate::abi::{self, FmCommand, FmHostApi, FmMenuItem, FmStatus, FmStr, FmStrList};
use std::fmt;
use std::path::PathBuf;

/// Handle to filemar's plugin host, given to [`crate::Plugin::load`]. Cheap to clone and usable from any thread.
///
/// It is valid until the plugin is dropped (the host's `shutdown`): a plugin that hands clones to its own threads
/// must stop and join them in its `Drop`.
#[derive(Clone, Copy)]
pub struct Host {
    api: FmHostApi,
}

// SAFETY: the ABI makes every host function thread-safe and the table valid until `shutdown` (see the type docs).
unsafe impl Send for Host {}
// SAFETY: as above; `Host` has no interior mutability of its own.
unsafe impl Sync for Host {}

impl Host {
    /// Wraps the host's table.
    ///
    /// # Safety
    /// `api` must come from the host (`init`) and have at least the fields of this API version.
    pub(crate) unsafe fn new(api: FmHostApi) -> Host {
        Host { api }
    }

    /// API version of the host as `(major, minor)`.
    pub fn api_version(&self) -> (u16, u16) {
        (self.api.api_major, self.api.api_minor)
    }

    /// Writes to the plugin's log (Settings → Plugins shows it).
    pub fn log(&self, level: LogLevel, message: &str) {
        // SAFETY: valid table (type invariant); the string is borrowed for the call only.
        unsafe { (self.api.log)(self.api.host, level as u32, FmStr::new(message)) }
    }

    pub fn error(&self, message: &str) {
        self.log(LogLevel::Error, message);
    }

    pub fn warn(&self, message: &str) {
        self.log(LogLevel::Warn, message);
    }

    pub fn info(&self, message: &str) {
        self.log(LogLevel::Info, message);
    }

    /// Registers a command (command palette, shortcuts; menu items and buttons run commands).
    pub fn register_command(&self, command: &Command<'_>) -> Result<(), Error> {
        let raw = FmCommand {
            size: size_of::<FmCommand>(),
            id: FmStr::new(command.id),
            title: FmStr::new(command.title),
            description: FmStr::new(command.description),
            shortcut: FmStr::new(command.shortcut),
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.register_command)(self.api.host, &raw) })
    }

    /// Registers a context menu entry that runs one of this plugin's commands.
    pub fn register_menu_item(&self, item: &MenuItem<'_>) -> Result<(), Error> {
        let extensions: Vec<FmStr> = item.extensions.iter().map(|e| FmStr::new(e)).collect();
        let raw = FmMenuItem {
            size: size_of::<FmMenuItem>(),
            id: FmStr::new(item.id),
            command: FmStr::new(item.command),
            targets: item.targets.0,
            extensions: FmStrList::new(&extensions),
        };
        // SAFETY: valid table; `raw`, `extensions` and the strings live for the call.
        check(unsafe { (self.api.register_menu_item)(self.api.host, &raw) })
    }

    /// Removes a contribution by id; removing a command also removes the menu items that run it.
    pub fn unregister(&self, id: &str) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call only.
        check(unsafe { (self.api.unregister)(self.api.host, FmStr::new(id)) })
    }

    /// The plugin's own folder for data and settings (exists; kept across updates, deleted with the plugin).
    pub fn storage_dir(&self) -> PathBuf {
        PathBuf::from(self.host_string(self.api.storage_dir))
    }

    /// filemar's UI language as a BCP 47 tag (today the primary language only: `"en"`, `"de"`).
    pub fn language(&self) -> String {
        self.host_string(self.api.language)
    }

    fn host_string(&self, f: unsafe extern "C" fn(*mut std::ffi::c_void) -> FmStr) -> String {
        // SAFETY: valid table; host strings live until `shutdown`, and we copy at once.
        unsafe { f(self.api.host).as_str() }.unwrap_or_default().to_owned()
    }
}

fn check(status: FmStatus) -> Result<(), Error> {
    if status == FmStatus::OK { Ok(()) } else { Err(Error(status)) }
}

/// A command; see [`crate::abi::FmCommand`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Command<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// Default shortcut in GPUI's keystroke notation (`"ctrl-shift-t"`); empty for none.
    pub shortcut: &'a str,
}

/// A context menu entry; see [`crate::abi::FmMenuItem`].
#[derive(Clone, Copy, Debug)]
pub struct MenuItem<'a> {
    pub id: &'a str,
    /// Id of a command this plugin registered.
    pub command: &'a str,
    pub targets: MenuTargets,
    /// For files: only when every selected file has one of these extensions (no dot). Empty: all files.
    pub extensions: &'a [&'a str],
}

/// Where a [`MenuItem`] appears; combine with `|`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuTargets(pub u32);

impl MenuTargets {
    pub const FILES: MenuTargets = MenuTargets(abi::MENU_FILES);
    pub const FOLDERS: MenuTargets = MenuTargets(abi::MENU_FOLDERS);
    pub const BACKGROUND: MenuTargets = MenuTargets(abi::MENU_BACKGROUND);
    pub const DRIVES: MenuTargets = MenuTargets(abi::MENU_DRIVES);
    pub const SIDEBAR: MenuTargets = MenuTargets(abi::MENU_SIDEBAR);
    /// Files and folders.
    pub const ITEMS: MenuTargets = MenuTargets(abi::MENU_FILES | abi::MENU_FOLDERS);

    /// Whether every flag of `other` is set.
    pub const fn contains(self, other: MenuTargets) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for MenuTargets {
    type Output = MenuTargets;
    fn bitor(self, rhs: MenuTargets) -> MenuTargets {
        MenuTargets(self.0 | rhs.0)
    }
}

/// Log levels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum LogLevel {
    Error = abi::LOG_ERROR,
    Warn = abi::LOG_WARN,
    Info = abi::LOG_INFO,
    Debug = abi::LOG_DEBUG,
}

/// A host call failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error(pub FmStatus);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            FmStatus::INVALID_ARGUMENT => "invalid argument",
            FmStatus::DUPLICATE_ID => "id already registered",
            FmStatus::NOT_FOUND => "no contribution with this id",
            FmStatus::UNSUPPORTED => "not supported by this filemar",
            _ => "failed",
        })
    }
}

impl std::error::Error for Error {}
