//! Cloud and remote locations (phase 27). filemar speaks no cloud protocol: it shows the folders that sync clients
//! (OneDrive, Nextcloud, Dropbox, …) keep on the disk or mount and runs rsync as an external program. This module holds the
//! model without any I/O: the clients (`provider`), stable ids for hiding entries, the settings, the parsers of the clients'
//! configuration files (`clients`, `onedrive`, `rclone`), of their virtual files (`virtual_files`) and of rsync's output (`rsync`), and how an rsync run ended (`outcome`).

mod clients;
mod model;
mod onedrive;
mod outcome;
mod provider;
mod rclone;
mod rsync;
mod server;
mod virtual_files;

pub use clients::ClientConfig;
pub use model::{
    CloudFolder, CloudId, CloudSectionEntry, CloudSettings, DropboxAccount, RsyncProgram, RsyncSettings, StorageFolder,
};
pub use onedrive::onedrive_sync_dir;
pub use outcome::{PairProblem, SyncFailure, SyncOutcome, SyncRun};
pub use provider::{CloudProvider, CloudSign};
pub use rclone::{RcloneConfig, RcloneRemote};
pub use rsync::{
    Direction, DryRun, PairSide, RsyncPathFlavor, RunMode, SyncPair, SyncPairId, SyncRemote, SyncRemoteError,
    SyncRoute, parse_dry_run as parse_rsync_dry_run, parse_progress as parse_rsync_progress,
};
pub use virtual_files::{OPEN_VFS_DATA, OPEN_VFS_REGISTRATION, VirtualFiles, mark_placeholder, open_vfs_state};
