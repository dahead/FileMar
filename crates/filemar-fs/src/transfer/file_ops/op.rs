//! What a file operation is asked to do, what it needs from its surroundings and what it did.

use crate::path::ItemPath;
use crate::path::PathCase;
use crate::vfs::Files;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::cause::OpCause;
use super::conflict::ConflictHandler;

/// Whether items going to another place stay where they were (a copy) or leave it (a move).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferMode {
    Copy,
    Move,
}

impl From<TransferMode> for OpKind {
    fn from(mode: TransferMode) -> OpKind {
        match mode {
            TransferMode::Copy => OpKind::Copy,
            TransferMode::Move => OpKind::Move,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Copy,
    Move,
    /// Permanent delete.
    Delete,
    /// Move to the recycle bin / trash (through the platform layer).
    Trash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpRequest {
    pub kind: OpKind,
    pub sources: Vec<ItemPath>,
    /// Target folder for copy and move.
    pub target: Option<ItemPath>,
}

impl OpRequest {
    /// A source or the target is on a server: the operation runs without trash and undo.
    pub fn involves_server(&self) -> bool {
        self.target.iter().chain(&self.sources).any(|p| !p.is_local())
    }
}

/// Recycle bin / trash, provided by the platform layer.
pub trait Trash: Send + Sync {
    /// Moves `paths` to the trash; returns an error for every path that could not be moved.
    fn trash(&self, paths: &[PathBuf]) -> Vec<OpError>;
    /// Restores, for each of `originals`, the most recently trashed item that came from there (undo); returns an
    /// error for every path that could not be restored. One call for all of them, so the trash is listed once and
    /// not once per item.
    fn restore(&self, originals: &[PathBuf]) -> Vec<OpError>;
}

/// What an operation needs from its surroundings.
#[derive(Clone)]
pub struct OpContext {
    pub case: PathCase,
    pub trash: Arc<dyn Trash>,
    pub files: Arc<dyn Files>,
    pub conflicts: Arc<dyn ConflictHandler>,
    /// The servers' connections; `None` where a server path cannot be reached (it then fails).
    pub hub: Option<&'static dyn crate::server::RemoteHub>,
}

/// What went wrong: the item it went wrong with (`None`: the operation as a whole, as when it could not start) and
/// why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpError {
    pub path: Option<PathBuf>,
    pub cause: OpCause,
}

impl OpError {
    pub fn new(path: PathBuf, cause: impl Into<OpCause>) -> Self {
        Self { path: Some(path), cause: cause.into() }
    }

    /// An error of the operation as a whole, not of one item.
    pub fn whole(cause: impl Into<OpCause>) -> Self {
        Self { path: None, cause: cause.into() }
    }

    /// The error `cause` at `path`.
    pub(crate) fn at(path: &Path, cause: impl Into<OpCause>) -> Self {
        Self::new(path.to_path_buf(), cause)
    }
}

impl std::fmt::Display for OpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.path {
            Some(path) => write!(f, "{}: {}", path.display(), self.cause),
            None => self.cause.fmt(f),
        }
    }
}

impl std::error::Error for OpError {}

/// What actually happened; the basis for the undo entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpOutcome {
    /// New items created by copying (top-most new paths).
    pub created: Vec<PathBuf>,
    /// (from, to) of moved items.
    pub moved: Vec<(PathBuf, PathBuf)>,
    pub trashed: Vec<PathBuf>,
    pub deleted: Vec<PathBuf>,
    pub errors: Vec<OpError>,
    pub cancelled: bool,
}

/// The first of `sources` that `target` is or lies in, by the paths' text on the same side (no disk access, so the
/// UI can refuse the operation before it starts): a folder cannot be copied or moved into itself. Links into a
/// source are only found by the running operation.
pub fn into_itself<'a>(sources: &'a [ItemPath], target: &ItemPath, case: PathCase) -> Option<&'a ItemPath> {
    sources.iter().find(|source| match (source, target) {
        (ItemPath::Local(source), ItemPath::Local(target)) => case.is_under(target, source),
        (ItemPath::Remote(source), ItemPath::Remote(target)) => case.is_under(&target.to_path(), &source.to_path()),
        _ => false,
    })
}
