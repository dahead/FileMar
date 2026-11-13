//! [`Host`]'s actions of API 0.3: navigate, refresh, open, notifications and progress. Selecting is in
//! [`super::select`], file operations in [`super::ops`] (API 0.5).

use super::{Error, Host, Level, NavTarget, ProgressFlags, ProgressId, check};
use crate::abi::{FmNavigate, FmStr, LOG_ERROR, LOG_INFO, LOG_WARN};

impl Host {
    /// Shows `path` (a folder, or a virtual folder such as `trash:`) and selects `select` (an item name) there.
    /// API 0.8: with [`NavTarget::Current`] or [`NavTarget::NewTab`], the path of a file that a running viewer
    /// provider shows opens the file's own tab (or activates the tab already showing it); `select` is ignored then.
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

    /// Shows a progress for long work: a card, or with [`ProgressFlags::STATUS_BAR`] a bar in the status bar
    /// (with [`ProgressFlags::CANCELLABLE`] the user can cancel it, see [`Host::progress_cancelled`]).
    pub fn progress_start(&self, title: &str, flags: ProgressFlags) -> ProgressId {
        // SAFETY: valid table; the string is borrowed for the call.
        ProgressId(unsafe { (self.api.progress_start)(self.api.host, FmStr::new(title), flags.0) })
    }

    /// Moves the progress (`None`: unknown how far) and sets its text (empty: unchanged).
    pub fn progress_update(&self, id: ProgressId, fraction: Option<f32>, text: &str) {
        let fraction = fraction.map_or(-1.0, |f| f.clamp(0.0, 1.0));
        // SAFETY: valid table; the string is borrowed for the call.
        unsafe { (self.api.progress_update)(self.api.host, id.0, fraction, FmStr::new(text)) }
    }

    /// Removes the progress card.
    pub fn progress_end(&self, id: ProgressId) {
        // SAFETY: valid table.
        unsafe { (self.api.progress_end)(self.api.host, id.0) }
    }

    /// Whether the user cancelled the progress (poll it while working).
    pub fn progress_cancelled(&self, id: ProgressId) -> bool {
        // SAFETY: valid table.
        unsafe { (self.api.progress_cancelled)(self.api.host, id.0) != 0 }
    }
}
