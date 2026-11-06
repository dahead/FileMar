//! Reading and writing transfer pipes with limits, so a peer that never closes or never reads its end cannot keep
//! a thread busy forever.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

/// How long a drag source or target may take for one transfer.
pub const TRANSFER_TIMEOUT: Duration = Duration::from_secs(5);
/// Upper bound for a file list (a few hundred thousand paths).
const MAX_SIZE: usize = 64 << 20;
/// Writes up to this size into a writable pipe do not block (POSIX `PIPE_BUF` on Linux).
const PIPE_BUF: usize = 4096;

/// Reads `pipe` to its end; `None` on timeout, error or oversized data.
pub fn read_all(mut pipe: io::PipeReader) -> Option<Vec<u8>> {
    let deadline = Instant::now() + TRANSFER_TIMEOUT;
    let mut data = Vec::new();
    let mut buf = [0u8; 16 << 10];
    loop {
        if !wait(&pipe, PollFlags::IN, deadline)? {
            continue;
        }
        match pipe.read(&mut buf) {
            Ok(0) => return Some(data),
            Ok(n) if data.len() + n <= MAX_SIZE => data.extend_from_slice(&buf[..n]),
            Ok(_) => return None,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// Writes `data` into the pipe a drop target gave us and closes it. Runs on its own short-lived thread; writes go in
/// chunks of at most `PIPE_BUF` after a readiness check, so they never block and the timeout covers a reader that
/// stops reading.
pub fn write_all(fd: OwnedFd, data: &[u8]) {
    let deadline = Instant::now() + TRANSFER_TIMEOUT;
    let mut file = File::from(fd);
    let mut rest = data;
    while !rest.is_empty() {
        match wait(&file, PollFlags::OUT, deadline) {
            Some(true) => {}
            Some(false) => continue,
            None => return,
        }
        match file.write(&rest[..rest.len().min(PIPE_BUF)]) {
            Ok(0) => return,
            Ok(n) => rest = &rest[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// Waits until `fd` is ready: `Some(true)` ready (or hung up), `Some(false)` interrupted, `None` timeout/error.
fn wait(fd: &impl std::os::fd::AsFd, flags: PollFlags, deadline: Instant) -> Option<bool> {
    let left = deadline.checked_duration_since(Instant::now())?;
    let timeout = Timespec::try_from(left).ok()?;
    let mut fds = [PollFd::new(fd, flags)];
    match poll(&mut fds, Some(&timeout)) {
        Ok(0) => None,
        Ok(_) => Some(true),
        Err(Errno::INTR) => Some(false),
        Err(_) => None,
    }
}
