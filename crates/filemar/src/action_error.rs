//! A request handed to the system that failed: what was asked ([`Action`]) and the system's answer, carried from the
//! worker that noticed it to the status bar and worded there. Where the items first had to become files on this
//! computer, the answer is a [`Cause`].

use crate::remote_files::MaterializeError;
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
    /// Creating a new item of this name.
    Create(String),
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
    Remove(LocalPath),
    /// Saving a compare result to a file.
    ExportCompare,
}

/// A request that failed: what was asked and why it failed (the system's answer, or a failure of filemar's own,
/// as when items of an archive could not be extracted).
#[derive(Debug)]
pub(crate) struct ActionError<E = io::Error> {
    pub(crate) action: Action,
    pub(crate) cause: E,
}

impl Action {
    /// This action failed with `cause`.
    pub(crate) fn failed<E>(self, cause: E) -> ActionError<E> {
        ActionError { action: self, cause }
    }
}

impl<E: fmt::Display> fmt::Display for ActionError<E> {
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
            Action::Create(name) => tf!("list.cannot_create", name, e),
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

impl<E: std::error::Error + 'static> std::error::Error for ActionError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

/// Why an action on items failed where they first had to become files on this computer (extracted from an archive,
/// downloaded from a server): that failed, or the system refused what was asked of it afterwards.
#[derive(Debug)]
pub(crate) enum Cause {
    Copies(MaterializeError),
    System(io::Error),
}

impl From<MaterializeError> for Cause {
    fn from(e: MaterializeError) -> Self {
        Cause::Copies(e)
    }
}

impl From<io::Error> for Cause {
    fn from(e: io::Error) -> Self {
        Cause::System(e)
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cause::Copies(e) => e.fmt(f),
            Cause::System(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Cause {}
