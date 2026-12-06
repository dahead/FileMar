//! The settings window's worker answers and the channel that brings them to the window.

use filemar_core::navigation::Favorite;
use filemar_core::settings::{LeftOut, Settings};
use futures::channel::mpsc::UnboundedSender;
use gpui::Task;
use std::path::PathBuf;

/// Results of the settings window's workers.
pub(crate) enum Msg {
    Autostart(Result<bool, String>),
    DefaultFm(Result<bool, String>),
    Backup(BackupDone),
    Favorites(FavoritesDone),
    /// The programs found for "Open with for folders".
    FolderPrograms(Vec<filemar_platform::FolderProgram>),
}

/// The answer of the settings backup's file dialogs and workers.
pub(crate) enum BackupDone {
    Exported(PathBuf),
    /// The file was read: its settings and the values this version could not read.
    Read(Box<Settings>, PathBuf, LeftOut),
    /// The current settings are saved as the second path; the first one's settings replace them.
    Imported(Box<Settings>, PathBuf, PathBuf),
    Failed(String),
    /// The file dialog was closed without a choice.
    Canceled,
}

/// The result of an import or export of the favorites.
pub(crate) enum FavoritesDone {
    /// The file was written: where and how many entries.
    Exported(PathBuf, usize),
    /// The favorites a file (or the system) lists.
    Imported(Vec<Favorite>),
    Failed(String),
    /// The file dialog was closed without a choice.
    Canceled,
}

/// The sender workers answer through, with the foreground task that hands each answer to the window.
pub(crate) struct Pump {
    tx: UnboundedSender<Msg>,
    _task: Task<()>,
}

impl Pump {
    pub(crate) fn new(tx: UnboundedSender<Msg>, task: Task<()>) -> Self {
        Pump { tx, _task: task }
    }

    /// A sender for a worker.
    pub(crate) fn sender(&self) -> UnboundedSender<Msg> {
        self.tx.clone()
    }
}
