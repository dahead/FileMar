//! The lanes of the blocking work every navigation starts (ui-base's `worker::Lanes`), one per drive: reading a
//! folder (per drive and list), the free space of a drive, the stats of changed entries (per drive and folder) and
//! the folder sizes. A drive that hangs holds up only its own lanes: going to another drive goes on at once, and
//! no threads pile up behind the hanging one.

use crate::app_state::discovery::current_mounts;
use filemar_fs::control::Control;
use filemar_fs::listing::{Change, DirReader};
use filemar_fs::path::LocalPath;
use filemar_fs::transfer::{DriveKey, drive_key};
use filemar_ui_base::worker::{LaneJob, LaneTask, Lanes};
use gpui::{App, EntityId, Global};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Hands the stats of a folder's changed entries to a list.
pub(crate) type StatSend = Box<dyn Fn(PathBuf, Vec<Change>) + Send>;

/// A list showing a folder whose changed entries are read: where their stats go.
pub(crate) struct StatReceiver {
    pub(crate) list: EntityId,
    pub(crate) send: StatSend,
}

/// The lane of a list's folder reads: one read at a time per drive and list.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ListLane {
    pub(crate) drive: DriveKey,
    pub(crate) list: EntityId,
}

/// The lane of a folder's stats: names that change while a stat waits for its drive are read with it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct StatLane {
    pub(crate) drive: DriveKey,
    pub(crate) folder: LocalPath,
}

/// Reads the stats of changed entries of `folder` and hands them to the lists showing it. A newer task for the same
/// folder is folded into a waiting one: its names are added, and so is its list.
pub(crate) struct StatTask {
    pub(crate) folder: LocalPath,
    pub(crate) names: Vec<OsString>,
    pub(crate) reader: Arc<dyn DirReader>,
    pub(crate) receivers: Vec<StatReceiver>,
}

impl LaneTask for StatTask {
    fn run(self) {
        let mut changes = Vec::with_capacity(self.names.len());
        let folder = &self.folder;
        self.reader
            .stat_names(folder, &self.names, &mut |name, meta| changes.push(Change { name: name.to_owned(), meta }));
        if let Some((last, rest)) = self.receivers.split_last() {
            for receiver in rest {
                (receiver.send)(self.folder.to_path_buf(), changes.clone());
            }
            (last.send)(self.folder.into_path_buf(), changes);
        }
    }

    fn merge(&mut self, next: Self) {
        for name in next.names {
            if !self.names.contains(&name) {
                self.names.push(name);
            }
        }
        for receiver in next.receivers {
            match self.receivers.iter_mut().find(|r| r.list == receiver.list) {
                Some(slot) => *slot = receiver,
                None => self.receivers.push(receiver),
            }
        }
    }
}

/// A run of "Calculate folder sizes": a newer one stops it, running or waiting.
pub(crate) struct SizesTask {
    pub(crate) control: Control,
    pub(crate) job: LaneJob,
}

impl LaneTask for SizesTask {
    fn run(self) {
        (self.job)()
    }

    fn merge(&mut self, next: Self) {
        self.control.cancel();
        *self = next;
    }

    fn control(&self) -> Option<Control> {
        Some(self.control.clone())
    }
}

/// The lanes of the app; made at the start.
pub(crate) struct WorkerLanes {
    /// Reading a folder, per drive and list.
    pub(crate) list: Lanes<ListLane, LaneJob>,
    /// The free space of a drive: the newest request wins.
    pub(crate) disk: Lanes<DriveKey, LaneJob>,
    /// The stats of changed entries, per drive and folder.
    pub(crate) stat: Lanes<StatLane, StatTask>,
    pub(crate) sizes: Lanes<DriveKey, SizesTask>,
}

impl Global for WorkerLanes {}

impl WorkerLanes {
    pub(crate) fn new() -> Self {
        Self {
            list: Lanes::new("list-folder"),
            disk: Lanes::new("disk-space"),
            stat: Lanes::new("watch-stat"),
            sizes: Lanes::new("folder-sizes"),
        }
    }

    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// The drive `path` is on, by the mount points known now. No I/O.
    pub(crate) fn drive(path: &Path, cx: &App) -> DriveKey {
        drive_key(path, &current_mounts(cx))
    }
}

/// Logs a lane's task that could not start (`what`: the thread's name).
pub(crate) fn log_failed(what: &str, started: std::io::Result<()>) {
    if let Err(e) = started {
        filemar_ui_base::trace::log(&format!("filemar: cannot start the {what} thread: {e}"));
    }
}
