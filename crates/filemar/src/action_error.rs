//! A request handed to the system that failed: what was asked ([`Action`]) and the system's answer, carried from the
//! worker that noticed it to the status bar and worded there.

use filemar_core::update::HttpsUrl;
use filemar_fs::path::{LocalPath, Place};
use filemar_i18n::tf;
use filemar_platform::DevicePath;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// What was asked of the system.
#[derive(Debug)]
pub(crate) enum Action {
    /// Opening an item with its default application (or a chosen one, in the system's own dialog).
    Open(PathBuf),
    /// Opening a folder in the system's file manager.
    OpenFolder(Place),
    /// Opening a web page in the browser.
    OpenPage(HttpsUrl),
    /// Opening an item with this application (its name).
    OpenWith {
        path: PathBuf,
        app: String,
    },
    OpenTerminal,
    /// Starting a program (its name: a custom command, a folder program).
    Run(String),
    /// Creating a shortcut to the item of this name.
    CreateShortcut(String),
    ShowSystemMenu,
    /// Extracting items of an archive (or a server's items) to hand them on.
    Extract,
    ReadClipboard,
    /// Putting items on the clipboard.
    UseClipboard,
    /// Handing dragged files to another program.
    DragOut,
    /// Connecting the remembered network drive at this path.
    Connect(LocalPath),
    /// Disconnecting the network drive or unmounting the mount at this path.
    Disconnect(LocalPath),
    Mount(DevicePath),
    /// Unmounting or ejecting the volume at this path.
    Remove(PathBuf),
    /// Saving a compare result to a file.
    ExportCompare,
}

/// A request that failed: what was asked and why it failed.
#[derive(Debug)]
pub(crate) struct ActionError {
    pub(crate) action: Action,
    pub(crate) cause: io::Error,
}

impl Action {
    /// This action failed with `cause`.
    pub(crate) fn failed(self, cause: io::Error) -> ActionError {
        ActionError { action: self, cause }
    }
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let e = &self.cause;
        let text = match &self.action {
            Action::Open(path) => tf!("common.cannot_open", path.display(), e),
            Action::OpenFolder(place) => tf!("common.cannot_open", place, e),
            Action::OpenPage(page) => tf!("common.cannot_open", page, e),
            Action::OpenWith { path, app } => tf!("openwith.cannot_open", path.display(), app, e),
            Action::OpenTerminal => tf!("common.cannot_open_terminal", e),
            Action::Run(name) => tf!("app.cannot_run", name, e),
            Action::CreateShortcut(name) => tf!("common.cannot_create_shortcut", name, e),
            Action::ShowSystemMenu => tf!("app.cannot_show_system_menu", e),
            Action::Extract => tf!("common.cannot_extract_archive", e),
            Action::ReadClipboard => tf!("clipboard.read_failed_error", e),
            Action::UseClipboard => tf!("clipboard.could_not_use_clipboard", e),
            Action::DragOut => tf!("common.files_cannot_dragged_other", e),
            Action::Connect(path) => tf!("network.cannot_connect", path.to_string_lossy(), e),
            Action::Disconnect(path) => tf!("network.cannot_disconnect", path.to_string_lossy(), e),
            Action::Mount(device) => tf!("drive.cannot_mount", device, e),
            Action::Remove(path) => tf!("drive.cannot_remove", path.to_string_lossy(), e),
            Action::ExportCompare => tf!("compare.export_failed", e),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for ActionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}
