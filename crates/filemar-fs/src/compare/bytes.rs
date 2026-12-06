//! Comparing two files byte by byte ([`compare_bytes`]), with the answer as a [`ByteVerdict`]: the same, different,
//! not readable, or stopped before an answer.

use super::listings::Verdict;
use crate::control::{Cancelled, Control};
use crate::transfer::IoFailure;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// What a byte comparison of two files found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ByteVerdict {
    Same,
    Differs,
    /// A file could not be read: the system's reason.
    Unreadable(IoFailure),
    /// Stopped before it knew.
    Stopped,
}

impl ByteVerdict {
    /// What it decided (`None`: unreadable or stopped, nothing decided).
    pub fn verdict(&self) -> Option<Verdict> {
        match self {
            ByteVerdict::Same => Some(Verdict::Same),
            ByteVerdict::Differs => Some(Verdict::Differs),
            ByteVerdict::Unreadable(_) | ByteVerdict::Stopped => None,
        }
    }
}

impl From<Verdict> for ByteVerdict {
    fn from(verdict: Verdict) -> Self {
        match verdict {
            Verdict::Same => ByteVerdict::Same,
            Verdict::Differs => ByteVerdict::Differs,
        }
    }
}

/// Byte-by-byte comparison of two files (stops at the first difference; cancellable). Regular files only: opening
/// a named pipe blocks for good, and a device reads without end.
pub fn compare_bytes(a: &Path, b: &Path, control: &Control) -> ByteVerdict {
    match same_bytes(a, b, control) {
        Ok(true) => ByteVerdict::Same,
        Ok(false) => ByteVerdict::Differs,
        Err(e) if Cancelled::is(&e) => ByteVerdict::Stopped,
        Err(e) => ByteVerdict::Unreadable(e.into()),
    }
}

fn same_bytes(a: &Path, b: &Path, control: &Control) -> io::Result<bool> {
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
