//! Cloud and remote locations (phase 27). filemar speaks no cloud protocol: it shows the folders that sync clients
//! (OneDrive, Nextcloud, Dropbox, …) keep on the disk and runs rsync as an external program. This module holds the
//! model without any I/O: providers, stable ids for hiding entries, the settings, the parsers of the clients'
//! configuration files (`clients`) and of rsync's output (`rsync`).

mod clients;
mod model;
mod rsync;
mod server;

pub use clients::{parse_dropbox_info, parse_nextcloud_cfg};
pub use model::{CloudFolder, CloudId, CloudProvider, CloudSettings, DropboxAccount, RsyncSettings, merge};
pub use rsync::{
    Direction, DryRun, RsyncPathFlavor, RunMode, SyncPair, SyncPairId, SyncRun, is_remote as is_rsync_remote,
    parse_dry_run as parse_rsync_dry_run, parse_progress as parse_rsync_progress,
};
