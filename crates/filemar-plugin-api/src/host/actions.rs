//! [`Host`]'s actions of API 0.3: navigate, select, refresh, open, file operations, notifications and progress.

use super::{Error, FileOperation, Host, Level, NavTarget, OperationId, ProgressId, check, strs};
use crate::abi::{
    self, FmFileOperation, FmNavigate, FmSelect, FmStatus, FmStr, FmStrList, LOG_ERROR, LOG_INFO, LOG_WARN,
};

impl Host {
    /// Shows `path` (a folder, or a virtual folder such as `trash:`) and selects `select` (an item name) there.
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

    /// Selects the items named `names` in the active list (which must show `folder`; `None`: whatever it shows)
    /// and focuses `focus` (or the first one).
    pub fn select(&self, folder: Option<&str>, names: &[&str], focus: Option<&str>) -> Result<(), Error> {
        let names = strs(names);
        let raw = FmSelect {
            size: size_of::<FmSelect>(),
            folder: FmStr::new(folder.unwrap_or("")),
            names: FmStrList::new(&names),
            focus: FmStr::new(focus.unwrap_or("")),
        };
        // SAFETY: valid table; `raw`, `names` and the strings live for the call.
        check(unsafe { (self.api.select)(self.api.host, &raw) })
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

    /// Runs a file operation with filemar's engine; [`crate::Event::Operation`] with the returned id tells the
    /// result.
    pub fn file_operation(&self, operation: &FileOperation<'_>) -> Result<OperationId, Error> {
        let (kind, sources, target) = match operation {
            FileOperation::Copy { sources, target } => (abi::OP_COPY, *sources, *target),
            FileOperation::Move { sources, target } => (abi::OP_MOVE, *sources, *target),
            FileOperation::Trash { sources } => (abi::OP_TRASH, *sources, ""),
            FileOperation::Delete { sources } => (abi::OP_DELETE, *sources, ""),
            FileOperation::Rename { source, name } => (abi::OP_RENAME, std::slice::from_ref(source), *name),
        };
        let sources = strs(sources);
        let raw = FmFileOperation {
            size: size_of::<FmFileOperation>(),
            kind,
            sources: FmStrList::new(&sources),
            target: FmStr::new(target),
        };
        // SAFETY: valid table; `raw`, `sources` and the strings live for the call.
        let id = unsafe { (self.api.file_operation)(self.api.host, &raw) };
        if id == 0 { Err(Error(FmStatus::INVALID_ARGUMENT)) } else { Ok(OperationId(id)) }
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

    /// Shows a progress card for long work (`cancellable`: with a Cancel button, see [`Host::progress_cancelled`]).
    pub fn progress_start(&self, title: &str, cancellable: bool) -> ProgressId {
        let flags = if cancellable { abi::PROGRESS_CANCELLABLE } else { 0 };
        // SAFETY: valid table; the string is borrowed for the call.
        ProgressId(unsafe { (self.api.progress_start)(self.api.host, FmStr::new(title), flags) })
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
