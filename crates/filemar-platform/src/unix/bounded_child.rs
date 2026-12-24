//! Child processes that must not run for ever: stopping one with everything it started ([`kill_group`]),
//! running one for its output with a limit of time and of bytes ([`output_within`]), and one whose output is read
//! piece by piece, each within a limit of time ([`PipedChild`]). A file the user only looks at (a thumbnail, a
//! video's stills or frames) may be broken or huge; its decoder must not block a worker for good.

use std::io::{self, Read};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// Stops `child` and every process of its group (the child must lead its group, `process_group(0)`).
pub(crate) fn kill_group(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    // The child is not reaped yet, so its id (and the group's) cannot belong to another process.
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs `command` and returns what it wrote to its standard output; `None` when it failed, wrote more than `most`
/// bytes or did not end within `limit` (then it is stopped with everything it started). An error: it could not be
/// started.
pub(crate) fn output_within(mut command: Command, limit: Duration, most: usize) -> io::Result<Option<Vec<u8>>> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use std::os::unix::process::CommandExt as _;
    // A group of its own: at the limit the whole group is stopped. In the sandbox that is bwrap, whose end ends
    // everything inside it.
    command.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn()?;
    let Some(mut stdout) = child.stdout.take() else {
        kill_group(&mut child);
        return Ok(None);
    };
    let deadline = Instant::now() + limit;
    let mut out = Vec::new();
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(timeout) = Timespec::try_from(left) else { break };
        match poll(&mut [PollFd::new(&stdout, PollFlags::IN)], Some(&timeout)) {
            // The pipe has data or its writer is gone: the read returns at once.
            Ok(n) if n > 0 => match stdout.read(&mut chunk) {
                Ok(0) => {
                    drop(stdout);
                    return Ok(child.wait().is_ok_and(|status| status.success()).then_some(out));
                }
                Ok(n) if out.len() + n <= most => out.extend_from_slice(&chunk[..n]),
                Ok(_) => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            },
            Err(rustix::io::Errno::INTR) => {}
            _ => break,
        }
    }
    kill_group(&mut child);
    Ok(None)
}

/// A child process whose standard output is read piece by piece. Dropping it stops it with everything it started.
pub(crate) struct PipedChild {
    child: Child,
    stdout: ChildStdout,
}

impl PipedChild {
    /// Starts `command` in a group of its own, its standard output a pipe to here.
    pub(crate) fn start(mut command: Command) -> io::Result<PipedChild> {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn()?;
        match child.stdout.take() {
            Some(stdout) => Ok(PipedChild { child, stdout }),
            None => {
                kill_group(&mut child);
                Err(io::Error::other("the child has no standard output"))
            }
        }
    }

    /// Reads until `piece` is full or the child's output ends, and returns how many bytes were read (fewer than
    /// `piece` holds: the output ended). An error: the child wrote nothing for `limit`, or reading failed.
    pub(crate) fn fill_within(&mut self, piece: &mut [u8], limit: Duration) -> io::Result<usize> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let mut filled = 0;
        while filled < piece.len() {
            let timeout = Timespec::try_from(limit).map_err(|_| io::ErrorKind::InvalidInput)?;
            match poll(&mut [PollFd::new(&self.stdout, PollFlags::IN)], Some(&timeout)) {
                Ok(0) => return Err(io::ErrorKind::TimedOut.into()),
                // The pipe has data or its writer is gone: the read returns at once.
                Ok(_) => match self.stdout.read(&mut piece[filled..]) {
                    Ok(0) => break,
                    Ok(n) => filled += n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                },
                Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(filled)
    }
}

impl Drop for PipedChild {
    fn drop(&mut self) {
        kill_group(&mut self.child);
    }
}
