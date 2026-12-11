//! Child processes that must not run for ever: stopping one with everything it started ([`kill_group`]), and
//! running one for its output with a limit of time and of bytes ([`output_within`]). A file the user only looks at
//! (a thumbnail, a video's stills) may be broken or huge; its decoder must not block a worker for good.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Stops `child` and every process of its group (the child must lead its group, `process_group(0)`).
pub(super) fn kill_group(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    // The child is not reaped yet, so its id (and the group's) cannot belong to another process.
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs `command` and returns what it wrote to its standard output; `None` when it failed, wrote more than `most`
/// bytes or did not end within `limit` (then it is stopped with everything it started). An error: it could not be
/// started.
pub(super) fn output_within(mut command: Command, limit: Duration, most: usize) -> io::Result<Option<Vec<u8>>> {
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
