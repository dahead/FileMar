//! What a file operation is asked to do, what it needs from its surroundings and what it did.

use crate::path::{ItemPath, LocalPath, PathCase, PathKey, Place};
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

/// Whether items that go away go to the recycle bin / trash or are deleted for good.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// Move to the recycle bin / trash (through the platform layer).
    Trash,
    /// Permanent delete.
    Delete,
}

impl From<Removal> for OpKind {
    fn from(removal: Removal) -> OpKind {
        match removal {
            Removal::Trash => OpKind::Trash,
            Removal::Delete => OpKind::Delete,
        }
    }
}

/// What a file operation does: the transfer kinds ([`TransferMode`]) and the removal kinds ([`Removal`]). The job
/// queue's file jobs are of these kinds too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Copy,
    Move,
    /// Permanent delete.
    Delete,
    /// Move to the recycle bin / trash (through the platform layer).
    Trash,
}

/// One file operation: the target folder only where there is one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpRequest {
    /// Copy or move `sources` into the folder `target`.
    Transfer { mode: TransferMode, sources: Vec<ItemPath>, target: ItemPath },
    /// Delete `sources` for good.
    Delete { sources: Vec<ItemPath> },
    /// Move `sources` to the trash.
    Trash { sources: Vec<ItemPath> },
}

impl OpRequest {
    /// Trashes or deletes (`removal`) `sources`.
    pub fn remove(removal: Removal, sources: Vec<ItemPath>) -> OpRequest {
        match removal {
            Removal::Trash => OpRequest::Trash { sources },
            Removal::Delete => OpRequest::Delete { sources },
        }
    }

    pub fn kind(&self) -> OpKind {
        match self {
            OpRequest::Transfer { mode, .. } => (*mode).into(),
            OpRequest::Delete { .. } => OpKind::Delete,
            OpRequest::Trash { .. } => OpKind::Trash,
        }
    }

    pub fn sources(&self) -> &[ItemPath] {
        match self {
            OpRequest::Transfer { sources, .. } | OpRequest::Delete { sources } | OpRequest::Trash { sources } => {
                sources
            }
        }
    }

    /// The folder a copy or move goes to.
    pub fn target(&self) -> Option<&ItemPath> {
        match self {
            OpRequest::Transfer { target, .. } => Some(target),
            OpRequest::Delete { .. } | OpRequest::Trash { .. } => None,
        }
    }

    /// A source or the target is on a server: the operation runs without trash and undo.
    pub fn involves_server(&self) -> bool {
        self.target().into_iter().chain(self.sources()).any(|p| !p.is_local())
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

/// An item moved from one path to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move<P> {
    pub from: P,
    pub to: P,
}

impl Move<LocalPath> {
    /// `moves` of items on this computer as moves of items anywhere, for [`Move::follow`].
    pub fn of_items(moves: &[Move<LocalPath>]) -> Vec<Move<ItemPath>> {
        moves
            .iter()
            .map(|m| Move { from: ItemPath::Local(m.from.clone()), to: ItemPath::Local(m.to.clone()) })
            .collect()
    }
}

/// Something that names an item by its path and goes along when the item, or a folder it lies in, is renamed or moved.
pub trait Follower: Sized {
    /// What it is after the one move `step`; `None` when that moved neither its item nor a folder the item lies in.
    fn after(&self, step: &Move<ItemPath>, case: PathCase) -> Option<Self>;
}

impl Follower for ItemPath {
    /// Below a folder that went from this computer to a server or back, an item is not followed.
    fn after(&self, Move { from, to }: &Move<ItemPath>, case: PathCase) -> Option<Self> {
        if self.same(from, case) { Some(to.clone()) } else { self.rebased(from, to, case) }
    }
}

impl Follower for Place {
    fn after(&self, Move { from, to }: &Move<ItemPath>, case: PathCase) -> Option<Self> {
        self.rebased(from, to, case)
    }
}

impl Follower for LocalPath {
    /// An item that went to a server has no path on this computer any more, so it is not followed there.
    fn after(&self, step: &Move<ItemPath>, case: PathCase) -> Option<Self> {
        match (&step.from, &step.to) {
            (ItemPath::Local(from), ItemPath::Local(to)) => self.rebased(from, to, case),
            (ItemPath::Local(_) | ItemPath::Remote(_), _) => None,
        }
    }
}

impl Follower for PathKey {
    fn after(&self, step: &Move<ItemPath>, case: PathCase) -> Option<Self> {
        let (from, to) = (step.from.to_path_buf(), step.to.to_path_buf());
        case.rebase(self.as_path(), &from, &to).map(|path| case.path_key(&path))
    }
}

impl Move<ItemPath> {
    /// What `item` is after `moves` were made, in that order; `None` when none of them moved it or a folder it lies
    /// in.
    ///
    /// Renames of several items of one folder happen at once (`1` to `2` and `2` to `3`, or two names swapped), so an
    /// item takes at most one of the moves out of each folder.
    pub fn follow<T: Follower>(moves: &[Move<ItemPath>], item: &T, case: PathCase) -> Option<T> {
        let mut now: Option<T> = None;
        let mut left: Vec<Option<ItemPath>> = Vec::new();
        for step in moves {
            let Some(next) = now.as_ref().unwrap_or(item).after(step, case) else { continue };
            let folder = step.from.parent();
            if !left.contains(&folder) {
                now = Some(next);
                left.push(folder);
            }
        }
        now
    }
}

/// What actually happened; the basis for the undo entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpOutcome {
    /// New items created by copying (top-most new paths).
    pub created: Vec<PathBuf>,
    /// Moved items.
    pub moved: Vec<Move<PathBuf>>,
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
