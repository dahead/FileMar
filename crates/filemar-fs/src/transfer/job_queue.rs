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
//! - A small job slips through ([`is_small`]): once its sources are counted and they are small, it starts at once.

use crate::control::{Cancelled, Control};
use crate::path::LocalPath;
use crate::path::PathCase;
use crate::path::Server;
use crate::server::RemotePath;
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
    Copy,
    Move,
    /// Permanent delete.
    Delete,
    /// Move to the recycle bin / trash.
    Trash,
    /// Pack items into an archive.
    Pack,
    /// Unpack archives.
    Unpack,
    /// Compare files.
    Compare,
    /// A sync pair (rsync).
    Sync,
    /// Empty the trash.
    EmptyTrash,
    /// Restore trash items, create links and other quick work.
    Other,
}

impl JobKind {
    /// Whether a job of this kind on `drives` waits for other jobs on its drives (see the module rules).
    pub fn queues(self, drives: &[DriveKey]) -> bool {
        match self {
            JobKind::Copy
            | JobKind::Delete
            | JobKind::Pack
            | JobKind::Unpack
            | JobKind::Compare
            | JobKind::Sync
            | JobKind::EmptyTrash => true,
            // Within one drive (or one server) a move is a rename.
            JobKind::Move => drives.len() > 1,
            JobKind::Trash | JobKind::Other => false,
        }
    }
}

/// Whether counted sources are small enough to start at once although their drive is busy.
pub(crate) fn is_small(bytes: u64, items: u64) -> bool {
    bytes <= SMALL_BYTES && items <= SMALL_ITEMS
}

/// Counts `paths` with everything below them, but only as far as it takes to know whether they are small: the
/// (bytes, items) when they are, `None` when they are not; `Err` when `control` was cancelled.
pub fn small_totals(paths: &[LocalPath], control: &Control) -> Result<Option<(u64, u64)>, Cancelled> {
    let mut t = Totals::default();
    let over = |t: &Totals| !is_small(t.bytes, t.items);
    for path in paths {
        let completion = add_totals(path, &mut t, control, &over);
        // Stopped by the limit or by a cancel; the limit is also reached by the last item counted.
        if !completion.is_done() || over(&t) {
            return if control.is_cancelled() { Err(Cancelled) } else { Ok(None) };
        }
    }
    Ok(Some((t.bytes, t.items)))
}

/// A drive as the queue tells drives apart: jobs with an equal key use the same drive. Only [`drive_key`] makes one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DriveKey {
    /// Every path on one server is on one drive.
    Server(Server),
    /// A mount point or a root, as the file system's case rules compare it.
    Volume(String),
}

/// The drive `path` is on: the server for a server path, the longest of `mounts` (mount points of drives and
/// network locations) the path is under, else its root. `case` decides how mount points compare.
pub fn drive_key(path: &Path, mounts: &[PathBuf], case: PathCase) -> DriveKey {
    if let Some(remote) = RemotePath::parse(path) {
        return DriveKey::Server(remote.server);
    }
    let longest = mounts.iter().filter(|m| case.is_under(path, m)).max_by_key(|m| m.as_os_str().len());
    DriveKey::Volume(match longest {
        Some(mount) => case.path_key(mount),
        None => case.path_key(&root_of(path)),
    })
}

/// The drives of `paths`, each once, in the order first met.
pub fn drives<'a>(paths: impl IntoIterator<Item = &'a Path>, mounts: &[PathBuf], case: PathCase) -> Vec<DriveKey> {
    let mut found: Vec<DriveKey> = Vec::new();
    for path in paths {
        let key = drive_key(path, mounts, case);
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
    pub state: QueueState,
    pub drives: &'a [DriveKey],
}

/// What becomes of a waiting job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Its drives are free: start it now.
    Start,
    /// It waits behind the entry with this index: the job right before it on one of its drives (running, or the
    /// last earlier waiting one).
    Behind(usize),
}

/// The verdict for every waiting entry (`None` for the others), in queue order.
pub fn plan(entries: &[QueueEntry]) -> Vec<Option<Verdict>> {
    // The job each drive is busy with or promised to: running ones first, then waiting ones in order (first come,
    // first served).
    let mut holders: Vec<(&DriveKey, usize)> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if e.state == QueueState::Running {
            for d in e.drives {
                if !holders.iter().any(|&(h, _)| h == d) {
                    holders.push((d, i));
                }
            }
        }
    }
    let mut verdicts = vec![None; entries.len()];
    for (i, e) in entries.iter().enumerate() {
        if e.state != QueueState::Waiting {
            continue;
        }
        let blocker = e.drives.iter().find_map(|d| holders.iter().find(|&&(h, _)| h == d).map(|&(_, j)| j));
        verdicts[i] = Some(match blocker {
            Some(j) => Verdict::Behind(j),
            None => Verdict::Start,
        });
        // Started or not, it is the job right before the next one on its drives.
        for d in e.drives {
            match holders.iter_mut().find(|(h, _)| *h == d) {
                Some(holder) => holder.1 = i,
                None => holders.push((d, i)),
            }
        }
    }
    verdicts
}
