//! Starting programs filemar does not wait for.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// Starts a program without waiting for it; a background thread reaps it when it exits.
pub(super) fn spawn_detached<S: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: &[S],
    dir: Option<&Path>,
) -> io::Result<()> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn()?;
    std::thread::Builder::new().name("reap-child".into()).spawn(move || child.wait())?;
    Ok(())
}
