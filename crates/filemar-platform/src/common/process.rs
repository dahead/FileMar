//! Running a command-line program and reading what it prints.

use std::io;
use std::path::Path;

/// Runs `command` with `args` in `dir` and returns its standard output (both systems' `Launcher::capture`).
pub(crate) fn capture(
    mut command: std::process::Command,
    args: &[std::ffi::OsString],
    dir: Option<&Path>,
) -> io::Result<Vec<u8>> {
    use std::process::Stdio;
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let output = command.args(args).stdin(Stdio::null()).stderr(Stdio::piped()).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(io::Error::other(if message.is_empty() { output.status.to_string() } else { message }))
    }
}
