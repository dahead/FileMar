//! Conflicts: a file to copy or move already exists in the target. The worker asks a
//! [`ConflictHandler`] and blocks until the decision arrives.

use crate::listing::ItemMeta;
use std::path::PathBuf;
use std::sync::mpsc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub source: PathBuf,
    pub target: PathBuf,
    pub source_meta: ItemMeta,
    pub target_meta: ItemMeta,
    pub place: ConflictPlace,
}

/// Where the two files of a conflict are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPlace {
    /// Both on this computer.
    ThisComputer,
    /// One of them (or both) on a server.
    Server,
}

impl Conflict {
    /// Whether the contents of both files can be compared ([`compare_bytes`](crate::compare::compare_bytes)): only on this computer.
    pub fn contents_comparable(&self) -> bool {
        match self.place {
            ConflictPlace::ThisComputer => true,
            ConflictPlace::Server => false,
        }
    }

    /// Same size: worth offering a content comparison ([`compare_bytes`](crate::compare::compare_bytes)).
    pub fn same_size(&self) -> bool {
        self.source_meta.size == self.target_meta.size
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Replace,
    Skip,
    /// Keep the existing file and write the new one as "name (2).ext".
    KeepBoth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub resolution: Resolution,
    /// Apply to all further conflicts of this operation.
    pub for_all: bool,
}

pub trait ConflictHandler: Send + Sync {
    /// Called on the operation thread; may block. Returning `None` cancels the operation.
    fn resolve(&self, conflict: &Conflict) -> Option<Decision>;
}

/// Always the same answer (tests, "replace all" presets).
pub struct FixedDecision(pub Resolution);

impl ConflictHandler for FixedDecision {
    fn resolve(&self, _conflict: &Conflict) -> Option<Decision> {
        Some(Decision { resolution: self.0, for_all: true })
    }
}

/// How an operation answers its conflicts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConflictPolicy {
    /// The user decides each conflict (the operation's card asks).
    #[default]
    Ask,
    /// Every conflict gets this answer without asking.
    Fixed(Resolution),
}

/// A conflict waiting for the UI; answer through `reply` (dropping it cancels the operation).
pub struct ConflictRequest {
    pub conflict: Conflict,
    pub reply: mpsc::Sender<Decision>,
}

struct ChannelHandler {
    requests: mpsc::Sender<ConflictRequest>,
}

impl ConflictHandler for ChannelHandler {
    fn resolve(&self, conflict: &Conflict) -> Option<Decision> {
        let (reply, answer) = mpsc::channel();
        self.requests.send(ConflictRequest { conflict: conflict.clone(), reply }).ok()?;
        answer.recv().ok()
    }
}

/// A handler that forwards conflicts to the receiver (the UI polls it and shows the conflict dialog).
pub fn channel_handler() -> (std::sync::Arc<dyn ConflictHandler>, mpsc::Receiver<ConflictRequest>) {
    let (requests, receiver) = mpsc::channel();
    (std::sync::Arc::new(ChannelHandler { requests }), receiver)
}
