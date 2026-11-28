//! File operations: copy, move, delete and move to trash, each on its own thread with a count of the totals (for
//! copy and move on this computer on a thread of its own while the copy already runs), progress, pause / resume /
//! cancel and conflict decisions. They run as [`Job`]s, like the other operations of the panel (copy to new names,
//! new items, links, attributes, archives).
//!
//! Copy, move and delete have one engine on [`Vfs`](crate::vfs::Vfs), for this computer and servers alike: on this
//! computer it works through the platform's [`Files`], between file systems it streams the content. Only this
//! computer has a trash and undo.
//!
//! Rules:
//! - The operation always continues after an error; errors are collected as (path, message).
//! - Copying into the same folder creates "name - Copy.ext"; moving into the same folder does nothing.
//! - A folder is never copied or moved into itself or a subfolder of itself.
//! - Moving tries a rename first within one file system and falls back to copy + delete across volumes.
//! - Existing folders are merged; existing files are a conflict (replace, skip, keep both).
//! - Links are never followed: delete removes only the link, copy makes a link to the same target.
//! - Pipes, sockets and devices are not copied; each is reported.
//! - A file is never copied onto itself (the same file by another path or a hard link); replacing writes the new
//!   file under a temporary name first, so a cancelled or failed copy leaves the old file as it was.
//! - What the file system keeps with a file travels with it through the platform's [`Files`].

pub mod attrs;
mod conflict;
mod copy;
mod count;
mod engine;
mod files;
mod job;
pub mod links;
mod progress;
pub(crate) mod scan;
mod trash;

pub use conflict::{
    Conflict, ConflictHandler, ConflictPolicy, ConflictRequest, Decision, FixedDecision, Resolution, channel_handler,
    same_content,
};
pub use copy::copy_data;
pub(crate) use copy::{remove_entry, temp_sibling};
pub(crate) use engine::move_as;
pub use files::{FileIdentity, Files, Tick};
pub use job::{Job, JobResult};
pub use progress::{Phase, Progress, ProgressSnapshot};

use crate::control::Control;
use crate::paths::PathCase;
use crate::place::ItemPath;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
    pub hub: Option<&'static dyn crate::remote::RemoteHub>,
}

/// What went wrong with one item: its path and the text the user reads (translated where it is made).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpError {
    pub path: PathBuf,
    pub message: String,
}

impl OpError {
    pub fn new(path: PathBuf, message: impl Into<String>) -> Self {
        Self { path, message: message.into() }
    }
}

impl std::fmt::Display for OpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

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

impl OpOutcome {
    /// Errors as "path: message" lines, for copying to the clipboard.
    pub fn errors_text(&self) -> String {
        self.errors.iter().map(OpError::to_string).collect::<Vec<_>>().join("\n")
    }

    pub(crate) fn error(&mut self, path: &Path, message: impl Into<String>) {
        self.errors.push(OpError::new(path.to_path_buf(), message));
    }
}

/// Starts `request` as a job; its undo entry comes from [`UndoEntry::from_outcome`](crate::undo::UndoEntry), none
/// when a server is involved (nothing on a server can be restored).
pub fn start(request: OpRequest, ctx: OpContext) -> std::io::Result<Job> {
    let server = request.involves_server();
    let name = if server { "Remote".to_owned() } else { format!("{:?}", request.kind) };
    Job::spawn(&name, move |control, progress| {
        let outcome = run(&request, &ctx, control, progress);
        let undo = if server { None } else { crate::undo::UndoEntry::from_outcome(request.kind, &outcome) };
        JobResult { outcome, undo }
    })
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

/// Runs `request` on the calling thread.
pub fn run(request: &OpRequest, ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    progress.set_phase(Phase::Scanning);
    let mut outcome = OpOutcome::default();
    let server = request.involves_server();
    match request.kind {
        OpKind::Copy | OpKind::Move => match &request.target {
            Some(target) => engine::run(request, target, ctx, control, progress, &mut outcome),
            None => outcome.error(Path::new(""), crate::i18n::t("ops.no_target_folder")),
        },
        OpKind::Delete => engine::delete(&request.sources, ctx, control, progress, &mut outcome),
        // Servers have no trash.
        OpKind::Trash if server => {
            for source in &request.sources {
                outcome.error(&source.to_path_buf(), crate::i18n::t("remote.no_trash"));
            }
        }
        OpKind::Trash => {
            let sources: Vec<PathBuf> = request.sources.iter().map(ItemPath::to_path_buf).collect();
            trash::trash(&sources, ctx, control, progress, &mut outcome)
        }
    }
    outcome.cancelled = control.is_cancelled();
    progress.set_phase(if outcome.cancelled { Phase::Cancelled } else { Phase::Done });
    outcome
}
