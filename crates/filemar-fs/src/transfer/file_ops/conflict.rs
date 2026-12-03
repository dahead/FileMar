//! Conflicts: a file to copy or move already exists in the target. The worker asks a
//! [`ConflictHandler`] and blocks until the decision arrives.

use crate::control::Control;
use crate::listing::ItemMeta;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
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
    /// Whether the contents of both files can be compared ([`same_content`]): only on this computer.
    pub fn contents_comparable(&self) -> bool {
        match self.place {
            ConflictPlace::ThisComputer => true,
            ConflictPlace::Server => false,
        }
    }

    /// Same size: worth offering a content comparison ([`same_content`]).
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

/// Byte-by-byte comparison of two files (stops at the first difference; cancellable). Regular files only: opening
/// a named pipe blocks for good, and a device reads without end.
pub fn same_content(a: &Path, b: &Path, control: &Control) -> io::Result<bool> {
    let (mut fa, mut fb) = (crate::usage::open_regular(a)?, crate::usage::open_regular(b)?);
    if fa.metadata()?.len() != fb.metadata()?.len() {
        return Ok(false);
    }
    let (mut ba, mut bb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        control.checkpoint()?;
        let n = read_full(&mut fa, &mut ba)?;
        let m = read_full(&mut fb, &mut bb)?;
        if n != m || ba[..n] != bb[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

fn read_full(f: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match f.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}
