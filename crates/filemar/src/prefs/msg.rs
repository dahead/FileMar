//! The settings window's worker answers and the channel that brings them to the window.

use super::parts::os_switch::OsSetting;
use filemar_core::navigation::Favorite;
use filemar_core::settings::{ImportError, LeftOut, Settings};
use filemar_i18n::{t, tf};
use futures::channel::mpsc::UnboundedSender;
use gpui::Task;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// Results of the settings window's workers.
pub(crate) enum Msg {
    /// A setting kept by the OS was read or changed: whether it is on now, or why that failed.
    Os(OsSetting, io::Result<bool>),
    Backup(BackupDone),
    Favorites(FavoritesDone),
    /// "Clear data" is through: the kinds that could not be cleared in full.
    Cleared(Vec<crate::kept_data::ClearFailure>),
    /// The programs found for "Open with for folders".
    FolderPrograms(Vec<filemar_core::folder_apps::FolderApp>),
}

/// The answer of the settings backup's file dialogs and workers.
pub(crate) enum BackupDone {
    Exported(PathBuf),
    /// The file was read: its settings and the values this version could not read.
    Read {
        settings: Box<Settings>,
        from: PathBuf,
        left_out: LeftOut,
    },
    /// The current settings are kept as `kept_copy`; the settings of file `from` replace them.
    Imported {
        settings: Box<Settings>,
        from: PathBuf,
        kept_copy: PathBuf,
    },
    Failed(TransferFailure),
    /// The file dialog was closed without a choice.
    Canceled,
}

/// The result of an import or export of the favorites.
pub(crate) enum FavoritesDone {
    /// The file was written: where and how many entries.
    Exported {
        to: PathBuf,
        entries: usize,
    },
    /// The favorites a file (or the system) lists.
    Imported(Vec<Favorite>),
    Failed(TransferFailure),
    /// The file dialog was closed without a choice.
    Canceled,
}

/// Why an import or export of the settings window failed.
#[derive(Debug)]
pub(crate) enum TransferFailure {
    /// The system's file dialog did not open.
    FileDialog(Box<dyn std::error::Error + Send + Sync>),
    /// The file could not be read or written.
    File(io::Error),
    /// The system did not give what it keeps itself.
    System(io::Error),
    /// The file holds no settings this version can read.
    Import(ImportError),
}

impl fmt::Display for TransferFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransferFailure::FileDialog(e) => f.write_str(&tf!("prefs.file_dialog_could_not", e)),
            TransferFailure::File(e) => e.fmt(f),
            TransferFailure::System(e) => match filemar_platform::current().system().missing_grant(e) {
                Some(grant) => f.write_str(t(grant.hint())),
                None => e.fmt(f),
            },
            TransferFailure::Import(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for TransferFailure {}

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
