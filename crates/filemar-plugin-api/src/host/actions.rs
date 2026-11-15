//! [`Host`]'s actions: navigate, refresh, open, notifications. Selecting is in [`super::select`], file operations
//! in [`super::job`], work that takes long as a job there too.

use super::{Error, Host, Level, NavTarget, check};
use crate::abi::{FmNavigate, FmStr, LOG_ERROR, LOG_INFO, LOG_WARN};

impl Host {
    /// Shows `path` (a folder, a virtual folder such as `trash:`, or the path of a container node) and selects
    /// `select` (an item's full path or a node's path) there. With [`NavTarget::Current`] or [`NavTarget::NewTab`],
    /// the path of a file that a running viewer provider shows, or of a node whose contents filemar can read, opens
    /// its own tab (or activates the tab already showing it); `select` is ignored then.
    pub fn navigate(&self, path: &str, target: NavTarget, select: Option<&str>) -> Result<(), Error> {
        let raw = FmNavigate {
            size: size_of::<FmNavigate>(),
            path: FmStr::new(path),
            target: target as u32,
            select: FmStr::new(select.unwrap_or("")),
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.navigate)(self.api.host, &raw) })
    }

    /// Reads the lists showing `folder` again (`None`: the active list).
    pub fn refresh(&self, folder: Option<&str>) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.refresh)(self.api.host, FmStr::new(folder.unwrap_or(""))) })
    }

    /// Opens a file with its default application, or shows a folder in the active list.
    pub fn open(&self, path: &str) -> Result<(), Error> {
        // SAFETY: as `refresh`.
        check(unsafe { (self.api.open)(self.api.host, FmStr::new(path)) })
    }

    /// Shows a notification in the window the user works in.
    pub fn notify(&self, level: Level, title: &str, text: &str) {
        let level = match level {
            Level::Info => LOG_INFO,
            Level::Warning => LOG_WARN,
            Level::Error => LOG_ERROR,
        };
        // SAFETY: valid table; the strings are borrowed for the call.
        unsafe { (self.api.notify)(self.api.host, level, FmStr::new(title), FmStr::new(text)) }
    }
}
