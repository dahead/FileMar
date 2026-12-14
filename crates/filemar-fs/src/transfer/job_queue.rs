//! The automatic job queue: long jobs that use the same drive run one after another (two big copies on one disk
//! slow each other down, an HDD badly), jobs on different drives run side by side. Nothing is queued by hand.
//!
//! - A drive is found from the path alone, without I/O ([`drive_key`]): the longest known mount point the path is
//!   under, else the path's root (`C:\`, `\\server\share`, `/`); a server is a drive of its own
//!   (`sftp://user@host:port`).
//! - Which jobs queue ([`JobKind::queues`]): copies, moves across drives, deletes, packing, unpacking, emptying the
//!   trash, syncs and comparisons. A move within one drive and moving to the trash are renames, restoring and links
//!   are quick: they always start at once.
//! - Which waiting jobs may start ([`plan`]): a job waits while an earlier running or waiting job shares one of its
//!   drives (first come, first served per drive). A job paused by the user frees its drives; a held job neither
//!   runs nor blocks; a finished one is ignored. "Start now" is the caller starting a job without asking.
//! - Scans and searches have a lane of their own ([`JobKind::holds_drives`]): a scan of a folder (thumbnails and tags
//!   read ahead) or a search below it only reads, in the background, and a scan may take hours on a whole drive. It
//!   holds no drive, so it starts at once, waits for no job and keeps no job waiting; several run side by side.
//! - A small job slips through ([`Totals::is_small`]): once its sources are counted and they are small, it starts at
//!   once.

use crate::control::{Cancelled, Control};
use crate::path::LocalPath;
use crate::path::Server;
use crate::path::{MountPoints, PathKey};
use crate::server::RemotePath;
use crate::transfer::file_ops::OpKind;
use crate::transfer::file_ops::scan::{Totals, add_totals};
use std::path::{Component, Path, PathBuf};

/// A waiting job whose sources hold at most this many bytes …
pub(crate) const SMALL_BYTES: u64 = 64 << 20;
/// … and at most this many items starts at once.
pub(crate) const SMALL_ITEMS: u64 = 1_000;

crate::serial_type!(
    /// A job of the operations panel, for as long as the app runs; a comparison's result view is addressed by its
    /// job's id.
    pub JobId
);

/// What a job does: its icon and whether it queues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    /// Copy, move, delete or trash.
    Op(OpKind),
    /// Pack items into an archive.
    Pack,
    /// Unpack archives.
    Unpack,
    /// Compare files.
    Compare,
    /// A sync pair (rsync).
    Sync,
    /// Empty the trash (or delete some of its items for good).
    EmptyTrash,
    /// Restore trash items.
    Restore,
    /// Create symbolic links.
    Links,
    /// Replace duplicates with hard links.
    HardLinks,
    /// Read a folder with everything below it ahead (thumbnails, tags), in the scans' own lane.
    Scan,
    /// Search below a folder by name, content or a saved search's criteria, in the scans' lane; the list that
    /// started it shows the hits.
    Search,
}

impl JobKind {
    /// A short name for the job's thread (not shown in the UI).
    pub fn name(self) -> &'static str {
        match self {
            JobKind::Op(OpKind::Copy) => "copy",
            JobKind::Op(OpKind::Move) => "move",
            JobKind::Op(OpKind::Delete) => "delete",
            JobKind::Op(OpKind::Trash) => "trash",
            JobKind::Pack => "pack",
            JobKind::Unpack => "unpack",
            JobKind::Compare => "compare",
            JobKind::Sync => "sync",
            JobKind::EmptyTrash => "empty trash",
            JobKind::Restore => "restore",
            JobKind::Links => "links",
            JobKind::HardLinks => "hard links",
            JobKind::Scan => "scan",
            JobKind::Search => "search",
        }
    }

    /// Whether a job of this kind on `drives` waits for other jobs on its drives (see the module rules).
    pub fn queues(self, drives: &[DriveKey]) -> bool {
        match self {
            JobKind::Op(OpKind::Copy | OpKind::Delete)
            | JobKind::Pack
            | JobKind::Unpack
            | JobKind::Compare
            | JobKind::Sync
            | JobKind::EmptyTrash => true,
            // Within one drive (or one server) a move is a rename.
            JobKind::Op(OpKind::Move) => drives.len() > 1,
            JobKind::Op(OpKind::Trash) | JobKind::Restore | JobKind::Links | JobKind::HardLinks => false,
            JobKind::Scan | JobKind::Search => false,
        }
    }

    /// Whether a job of this kind holds the drives it works on while it runs, so later jobs on them wait. A scan
    /// and a search do not: they run in a lane of their own, beside the file operations.
    pub fn holds_drives(self) -> bool {
        match self {
            JobKind::Op(_)
            | JobKind::Pack
            | JobKind::Unpack
            | JobKind::Compare
            | JobKind::Sync
            | JobKind::EmptyTrash
            | JobKind::Restore
            | JobKind::Links
            | JobKind::HardLinks => true,
            JobKind::Scan | JobKind::Search => false,
        }
    }

    /// Whether a finished job's card stays until it is closed: it holds the answer (a comparison).
    pub fn keeps_card(self) -> bool {
        self == JobKind::Compare
    }

    /// Whether a job of this kind goes as soon as it ends, without a finished card and without a record among the
    /// finished jobs: a search, whose result the list that started it shows (a search runs again with every pause
    /// in typing).
    pub fn leaves_record(self) -> bool {
        self != JobKind::Search
    }

    /// Whether a job of this kind finds items instead of working through counted ones: its progress is the number
    /// found so far (done items, no totals) and the folder it is in.
    pub fn finds(self) -> bool {
        self == JobKind::Search
    }
}

impl Totals {
    /// Whether counted sources are small enough to start at once although their drive is busy.
    pub fn is_small(&self) -> bool {
        self.bytes <= SMALL_BYTES && self.items <= SMALL_ITEMS
    }
}

/// Counts `paths` with everything below them, but only as far as it takes to know whether they are small: their
/// totals when they are, `None` when they are not; `Err` when `control` was cancelled.
pub fn small_totals(paths: &[LocalPath], control: &Control) -> Result<Option<Totals>, Cancelled> {
    let mut t = Totals::default();
    let over = |t: &Totals| !t.is_small();
    for path in paths {
        let completion = add_totals(path, &mut t, control, &over);
        // Stopped by the limit or by a cancel; the limit is also reached by the last item counted.
        if !completion.is_done() || over(&t) {
            return if control.is_cancelled() { Err(Cancelled) } else { Ok(None) };
        }
    }
    Ok(Some(t))
}

/// A drive as the queue tells drives apart: jobs with an equal key use the same drive. Only [`drive_key`] makes one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DriveKey {
    /// Every path on one server is on one drive.
    Server(Server),
    /// A mount point or a root, as the file system's case rules compare it.
    Volume(PathKey),
}

/// The drive `path` is on: the server for a server path, the volume of `mounts` (mount points of drives and
/// network locations) the path lies on, else its root.
pub fn drive_key(path: &Path, mounts: &MountPoints) -> DriveKey {
    if let Some(remote) = RemotePath::parse(path) {
        return DriveKey::Server(remote.server);
    }
    let case = mounts.case();
    DriveKey::Volume(match mounts.volume_of(path) {
        Some(mount) => case.path_key(mount),
        None => case.path_key(&root_of(path)),
    })
}

/// The drives of `paths`, each once, in the order first met.
pub fn drives<'a>(paths: impl IntoIterator<Item = &'a Path>, mounts: &MountPoints) -> Vec<DriveKey> {
    let mut found: Vec<DriveKey> = Vec::new();
    for path in paths {
        let key = drive_key(path, mounts);
        if !found.contains(&key) {
            found.push(key);
        }
    }
    found
}

/// `C:\` of `C:\data\a`, `\\server\share\` of a UNC path, `/` of an absolute Unix path; a relative path is its own
/// first component.
fn root_of(path: &Path) -> PathBuf {
    let mut root = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => root.push(c.as_os_str()),
            _ if root.as_os_str().is_empty() => {
                root.push(c.as_os_str());
                break;
            }
            _ => break,
        }
    }
    root
}

/// A job's place in the queue, as [`plan`] sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueState {
    /// Its worker runs: its drives are busy.
    Running,
    /// Started, then paused by the user: its drives are free.
    Paused,
    /// Not started yet, waiting for its drives.
    Waiting,
    /// Not started yet and held by the user: it neither starts nor blocks.
    Held,
    /// Ended (done, failed or cancelled).
    Finished,
}

/// One job in queue order.
#[derive(Clone, Copy, Debug)]
pub struct QueueEntry<'a> {
    pub job: JobId,
    pub state: QueueState,
    pub drives: &'a [DriveKey],
}

/// What becomes of a waiting job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Its drives are free: start it now.
    Start,
    /// It waits behind this job: the one right before it on one of its drives (running, or the last earlier
    /// waiting one).
    Behind(JobId),
}

/// The verdict for every waiting entry, in queue order (the others have none).
pub fn plan(entries: &[QueueEntry]) -> Vec<(JobId, Verdict)> {
    // The job each drive is busy with or promised to: running ones first, then waiting ones in order (first come,
    // first served).
    let mut holders: Vec<(&DriveKey, JobId)> = Vec::new();
    for e in entries.iter().filter(|e| e.state == QueueState::Running) {
        for d in e.drives {
            if !holders.iter().any(|&(h, _)| h == d) {
                holders.push((d, e.job));
            }
        }
    }
    let mut verdicts = Vec::new();
    for e in entries.iter().filter(|e| e.state == QueueState::Waiting) {
        let blocker = e.drives.iter().find_map(|d| holders.iter().find(|&&(h, _)| h == d).map(|&(_, j)| j));
        verdicts.push((e.job, blocker.map_or(Verdict::Start, Verdict::Behind)));
        // Started or not, it is the job right before the next one on its drives.
        for d in e.drives {
            match holders.iter_mut().find(|(h, _)| *h == d) {
                Some(holder) => holder.1 = e.job,
                None => holders.push((d, e.job)),
            }
        }
    }
    verdicts
}
