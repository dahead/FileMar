//! The safe wrapper around [`FmHostApi`]: what a Rust plugin can ask of filemar. Contributions and folder data are
//! here, the UI contributions of API 0.3 in [`ui`], information in [`info`], actions in [`actions`], API 0.4's places
//! in [`places`]; API 0.5's addressing in [`target`], selection in [`select`], file operations in [`ops`], tab and
//! window actions in [`tabs`] and general actions in [`general`].

mod actions;
mod answer;
mod canvas;
mod folder;
mod form;
mod general;
mod info;
mod info_types;
mod job;
mod node;
mod ops;
mod ops_types;
mod per_place;
mod places;
mod secrets;
mod select;
mod surface;
mod tabs;
mod target;
mod types;
mod ui;
mod ui_types;

#[cfg(test)]
mod tests;

pub use form::{Control, ControlKind, DialogState, Form};
pub use general::*;
pub use info_types::*;
pub use job::JobShow;
pub use ops_types::*;
pub use per_place::{FileTypes, MenuPlace};
pub use secrets::wipe;
pub use select::{Select, SelectIn, SelectItems, SelectMode, SelectionInfo};
pub use surface::{CanvasSurface, NodeLayout, NodeSurface, Surface, SurfaceContent, SurfacePlace, SurfaceTargets};
pub use tabs::{TabAction, WindowAction};
pub use target::*;
pub use types::*;
pub use ui_types::*;

use crate::abi::{
    FmColumn, FmCommand, FmFolderData, FmHostApi, FmIcon, FmMark, FmMenuItem, FmStatus, FmStr, FmStrList,
};
use std::path::PathBuf;

/// Handle to filemar's plugin host, given to [`crate::Plugin::load`]. Cheap to copy and usable from any thread.
///
/// It works until the plugin is dropped (the host's `shutdown`): a plugin that hands copies to its own threads stops
/// and joins them in its `Drop`. A copy used later is harmless – its calls do nothing, queries fail – but the thread
/// keeps running in a plugin that is gone.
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
            drive_kinds: item.drive_kinds.0,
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

    /// Shows `text` in the status bar of the window the user works in (`error`: as an error message).
    pub fn show_status(&self, text: &str, error: bool) {
        let level = if error { LogLevel::Error } else { LogLevel::Info };
        // SAFETY: valid table; the string is borrowed for the call only.
        unsafe { (self.api.show_status)(self.api.host, level as u32, FmStr::new(text)) }
    }

    /// Sets the events [`crate::Plugin::event`] gets (replaces the previous set).
    pub fn subscribe(&self, events: Events) -> Result<(), Error> {
        // SAFETY: valid table.
        check(unsafe { (self.api.subscribe)(self.api.host, events.0) })
    }

    /// Registers a column of the details view, shown in the folders the plugin sets data for.
    pub fn register_column(&self, column: &Column<'_>) -> Result<(), Error> {
        let raw = FmColumn {
            size: size_of::<FmColumn>(),
            id: FmStr::new(column.id),
            title: FmStr::new(column.title),
            description: FmStr::new(column.description),
            width: column.width,
            align: column.align as u32,
            flags: (if column.sort { crate::abi::COLUMN_SORT } else { 0 })
                | (if column.group { crate::abi::COLUMN_GROUP } else { 0 })
                | (if column.filter { crate::abi::COLUMN_FILTER } else { 0 }),
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.register_column)(self.api.host, &raw) })
    }

    /// Registers a mark for [`Host::set_folder_data`].
    pub fn register_mark(&self, mark: &Mark<'_>) -> Result<(), Error> {
        let raw = FmMark {
            size: size_of::<FmMark>(),
            id: FmStr::new(mark.id),
            column: FmStr::new(mark.column),
            text: FmStr::new(mark.text),
            label: FmStr::new(mark.label),
            color: mark.color.light,
            color_dark: mark.color.dark,
            flags: (if mark.color_name { crate::abi::MARK_COLOR_NAME } else { 0 })
                | (if mark.tint_row { crate::abi::MARK_TINT_ROW } else { 0 }),
            icon: FmStr::new(mark.icon),
            overlay: FmStr::new(mark.overlay),
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.register_mark)(self.api.host, &raw) })
    }

    /// Registers an icon, or adds an image to one: another size, or the image for dark themes.
    pub fn register_icon(&self, icon: &Icon<'_>) -> Result<(), Error> {
        let expected = (icon.width as usize).checked_mul(icon.height as usize).and_then(|n| n.checked_mul(4));
        if expected != Some(icon.rgba.len()) {
            return Err(Error(FmStatus::INVALID_ARGUMENT));
        }
        let raw = FmIcon {
            size: size_of::<FmIcon>(),
            id: FmStr::new(icon.id),
            width: icon.width,
            height: icon.height,
            rgba: icon.rgba.as_ptr(),
            drive_kinds: icon.drive_kinds.0,
            dark: u32::from(icon.dark),
        };
        // SAFETY: valid table; `raw`, the pixels (length checked above) and the strings live for the call.
        check(unsafe { (self.api.register_icon)(self.api.host, &raw) })
    }

    /// Sets the plugin's data of one folder (marks of its items, cell texts, status bar text), replacing the
    /// previous data of that folder. Callable from any thread, e.g. when a background job finished.
    pub fn set_folder_data(&self, data: &FolderData<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the raw data, its lists and their strings live for the call.
        check(data.with_raw(|raw| unsafe { (self.api.set_folder_data)(self.api.host, raw) }))
    }

    /// Removes the plugin's data of `folder`; `None`: of every folder.
    pub fn clear_folder_data(&self, folder: Option<&str>) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call only.
        check(unsafe { (self.api.clear_folder_data)(self.api.host, FmStr::new(folder.unwrap_or(""))) })
    }

    /// filemar's version (`"1.4.0"`).
    pub fn app_version(&self) -> String {
        self.host_string(self.api.app_version)
    }

    /// `text` in filemar's language from the plugin's translations (`i18n/<language>.po` next to its library);
    /// `text` itself when there is none. Texts the plugin registers are translated by the host already.
    pub fn translate(&self, text: &str) -> String {
        // SAFETY: valid table; the argument is borrowed for the call, the result lives at least as long as the
        // argument and is copied at once.
        unsafe { (self.api.translate)(self.api.host, FmStr::new(text)).as_str() }.unwrap_or(text).to_owned()
    }

    fn host_string(&self, f: unsafe extern "C" fn(*mut std::ffi::c_void) -> FmStr) -> String {
        // SAFETY: valid table; host strings live until `shutdown`, and we copy at once.
        unsafe { f(self.api.host).as_str() }.unwrap_or_default().to_owned()
    }
}

impl FolderData<'_> {
    /// Calls `f` with the raw data; everything it points to lives for the call.
    pub(crate) fn with_raw<R>(&self, f: impl FnOnce(&FmFolderData) -> R) -> R {
        let names: Vec<FmStr> = self.marks.iter().map(|m| FmStr::new(m.0)).collect();
        let ids: Vec<FmStr> = self.marks.iter().map(|m| FmStr::new(m.1)).collect();
        let cell_names: Vec<FmStr> = self.cells.iter().map(|c| FmStr::new(c.0)).collect();
        let cell_columns: Vec<FmStr> = self.cells.iter().map(|c| FmStr::new(c.1)).collect();
        let cell_texts: Vec<FmStr> = self.cells.iter().map(|c| FmStr::new(c.2)).collect();
        f(&FmFolderData {
            size: size_of::<FmFolderData>(),
            folder: FmStr::new(self.folder),
            names: FmStrList::new(&names),
            marks: FmStrList::new(&ids),
            status: FmStr::new(self.status),
            cell_names: FmStrList::new(&cell_names),
            cell_columns: FmStrList::new(&cell_columns),
            cell_texts: FmStrList::new(&cell_texts),
        })
    }
}

fn check(status: FmStatus) -> Result<(), Error> {
    if status == FmStatus::OK { Ok(()) } else { Err(Error(status)) }
}

/// Borrows `items` as [`FmStr`]s (the vector must outlive the [`FmStrList`] made from it).
fn strs(items: &[&str]) -> Vec<FmStr> {
    items.iter().map(|s| FmStr::new(s)).collect()
}

/// A sink that copies a string into `*user` (an `Option<String>`).
unsafe extern "C" fn string_sink(user: *mut std::ffi::c_void, value: FmStr) {
    // SAFETY: `user` is the `Option<String>` the caller passed for this call; the string is borrowed for the call.
    unsafe { *user.cast::<Option<String>>() = Some(value.as_str().unwrap_or_default().to_owned()) };
}
