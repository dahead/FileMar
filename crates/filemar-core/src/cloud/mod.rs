//! Cloud and remote locations (phase 27). filemar speaks no cloud protocol: it shows the folders that sync clients
//! (OneDrive, Nextcloud, Dropbox, …) keep on the disk and runs rsync as an external program. This module holds the
//! model without any I/O: providers, stable ids for hiding entries, the settings, the parsers of the clients'
//! configuration files (`clients`) and of rsync's output (`rsync`), and how an rsync run ended (`outcome`).

mod clients;
mod model;
mod outcome;
mod rsync;
mod server;

pub use clients::ClientConfig;
pub use model::{
    CloudFolder, CloudId, CloudProvider, CloudSettings, DropboxAccount, RsyncProgram, RsyncSettings, StorageFolder,
};
pub use outcome::{PairProblem, SyncFailure, SyncOutcome, SyncRun};
pub use rsync::{
    Direction, DryRun, PairSide, RsyncPathFlavor, RunMode, SyncPair, SyncPairId, SyncRemote, SyncRemoteError,
    SyncRoute, parse_dry_run as parse_rsync_dry_run, parse_progress as parse_rsync_progress,
};
