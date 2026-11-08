//! File operation engine: copy, move, delete and move to trash, each on its own thread with a scan
//! phase, progress, pause / resume / cancel and conflict decisions.
//!
//! Rules:
//! - The operation always continues after an error; errors are collected as (path, message).
//! - Copying into the same folder creates "name - Copy.ext"; moving into the same folder does nothing.
//! - A folder is never copied or moved into itself or a subfolder of itself.
//! - Moving tries a rename first and falls back to copy + delete across volumes.
//! - Existing folders are merged; existing files are a conflict (replace, skip, keep both).
//! - Linked folders are never entered: delete removes only the link, copy skips it.

mod conflict;
mod copy;
pub mod links;
mod progress;
mod remove;
mod scan;
mod transfer;

pub use conflict::{
    Conflict, ConflictHandler, ConflictRequest, Decision, FixedDecision, Resolution, channel_handler, same_content,
};
pub use progress::{Phase, Progress, ProgressSnapshot};

use crate::control::Control;
use crate::paths::PathCase;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;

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
    pub sources: Vec<PathBuf>,
    /// Target folder for copy and move.
    pub target: Option<PathBuf>,
}

/// Recycle bin / trash, provided by the platform layer.
pub trait Trash: Send + Sync {
    /// Moves `paths` to the trash; returns (path, message) for every path that could not be moved.
    fn trash(&self, paths: &[PathBuf]) -> Vec<(PathBuf, String)>;
    /// Restores the most recently trashed item that came from `original` (undo).
    fn restore(&self, original: &Path) -> std::io::Result<()>;
}

/// For tests and platforms without a trash: every request fails.
pub struct NoTrash;

impl Trash for NoTrash {
    fn trash(&self, paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
        paths.iter().map(|p| (p.clone(), crate::i18n::t("No trash available").to_owned())).collect()
    }

    fn restore(&self, _original: &Path) -> std::io::Result<()> {
        Err(std::io::Error::other(crate::i18n::t("No trash available")))
    }
}

/// What an operation needs from its surroundings.
#[derive(Clone)]
pub struct OpContext {
    pub case: PathCase,
    pub trash: Arc<dyn Trash>,
    pub conflicts: Arc<dyn ConflictHandler>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpError {
    pub path: PathBuf,
    pub message: String,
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
        self.errors.iter().map(|e| format!("{}: {}", e.path.display(), e.message)).collect::<Vec<_>>().join("\n")
    }

    pub(crate) fn error(&mut self, path: &Path, message: impl Into<String>) {
        self.errors.push(OpError { path: path.to_path_buf(), message: message.into() });
    }
}

/// A running operation.
pub struct Operation {
    pub request: OpRequest,
    pub control: Control,
    pub progress: Arc<Progress>,
    thread: Option<JoinHandle<OpOutcome>>,
}

impl Operation {
    /// Starts `request` on a new thread.
    pub fn start(request: OpRequest, ctx: OpContext) -> Operation {
        let control = Control::new();
        let progress = Arc::new(Progress::default());
        let thread = {
            let (request, control, progress) = (request.clone(), control.clone(), progress.clone());
            std::thread::Builder::new()
                .name(format!("filemar {:?}", request.kind))
                .spawn(move || run(&request, &ctx, &control, &progress))
                .expect("spawning the operation thread")
        };
        Operation { request, control, progress, thread: Some(thread) }
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Waits for the end of the operation.
    pub fn wait(mut self) -> OpOutcome {
        let thread = self.thread.take().expect("joined once");
        thread.join().unwrap_or_else(|_| OpOutcome {
            errors: vec![OpError { path: PathBuf::new(), message: crate::i18n::t("The operation crashed").into() }],
            ..Default::default()
        })
    }
}

/// Runs `request` on the calling thread.
pub fn run(request: &OpRequest, ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    progress.set_phase(Phase::Scanning);
    let mut outcome = OpOutcome::default();
    match request.kind {
        OpKind::Copy | OpKind::Move => match &request.target {
            Some(target) => transfer::run(request, target, ctx, control, progress, &mut outcome),
            None => outcome.error(Path::new(""), crate::i18n::t("No target folder")),
        },
        OpKind::Delete => remove::delete(&request.sources, control, progress, &mut outcome),
        OpKind::Trash => remove::trash(&request.sources, ctx, control, progress, &mut outcome),
    }
    outcome.cancelled = control.is_cancelled();
    progress.set_phase(if outcome.cancelled { Phase::Cancelled } else { Phase::Done });
    outcome
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
