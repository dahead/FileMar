//! Opening files: `xdg-open` (follows the desktop's defaults), or a chosen application from a desktop entry.

use super::desktop_entry::command_line;
use crate::AppInfo;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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

/// How long after its start a failed `xdg-open` is still the failure of opening: some desktops keep it running
/// until the application it started ends, and that application's own end is not ours to report.
const OPEN_FAILURE_TIME: Duration = Duration::from_secs(10);

pub fn open(path: &Path) -> io::Result<()> {
    // An address (`https://…`) is no path to look for.
    let address = path.to_str().is_some_and(|text| text.contains("://"));
    if !address && path.symlink_metadata().is_err() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} does not exist", path.display())));
    }
    // The path's own bytes, so a name that is no UTF-8 still opens.
    open_with_tool("xdg-open", &[path.as_os_str()], path)
        .or_else(|_| open_with_tool("gio", &[OsStr::new("open"), path.as_os_str()], path))
}

/// Starts `xdg-open` or `gio open` for `path`. Whether they found an application shows only in their exit code,
/// after this call returned: a failure goes to [`crate::failure`].
fn open_with_tool(tool: &str, args: &[&OsStr], path: &Path) -> io::Result<()> {
    let mut cmd = Command::new(tool);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn()?;
    let (started, path) = (Instant::now(), path.to_path_buf());
    std::thread::Builder::new().name("reap-child".into()).spawn(move || {
        let Ok(status) = child.wait() else { return };
        if let Some(reason) = open_failure(status.code()).filter(|_| started.elapsed() < OPEN_FAILURE_TIME) {
            crate::failure::report(filemar_core::tf!("common.cannot_open", path.display(), reason));
        }
    })?;
    Ok(())
}

/// Why opening failed, from the exit code of `xdg-open` (its manual: 2 no such file, 3 a tool is missing,
/// 4 the action failed – no application for the type is the usual one) or `gio open`. `None`: it worked.
fn open_failure(code: Option<i32>) -> Option<String> {
    use filemar_core::i18n::t;
    match code {
        Some(0) | None => None,
        Some(2) => Some(t("platform.file_does_not_exist").to_owned()),
        Some(3 | 4) => Some(t("platform.no_application_opens_type").to_owned()),
        Some(code) => Some(filemar_core::tf!("platform.systems_opener_ended_error", code)),
    }
}

/// Starts `program` with `args` in `dir` (`None`: filemar's own); a program that cannot be started without arguments (a document, a URL)
/// is opened with its default application instead.
pub fn launch(program: &OsStr, args: &[OsString], dir: Option<&Path>) -> io::Result<()> {
    match spawn_detached(program, args, dir) {
        Err(e) if args.is_empty() && matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied) => {
            spawn_detached("xdg-open", &[program], dir)
        }
        result => result,
    }
}

pub fn open_with(path: &Path, app: &AppInfo) -> io::Result<()> {
    let terminal = match app.terminal {
        true => Some(super::terminal::run_prefix().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, filemar_core::i18n::t("platform.no_terminal_emulator"))
        })?),
        false => None,
    };
    let args = command_line(app, path, terminal);
    let (program, rest): (&OsString, _) = args
        .split_first()
        .ok_or_else(|| io::Error::other(filemar_core::i18n::t("platform.desktop_entry_no_command")))?;
    spawn_detached(program, rest, path.parent())
}
