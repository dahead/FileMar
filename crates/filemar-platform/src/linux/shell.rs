//! Opening files: with the default application of their type from the desktop entries (`xdg-open` when there is
//! none), or with a chosen one.

use super::desktop_entry::command_line;
use crate::OpenFailure;
use crate::types::{AppInfo, AppStart, DesktopApp};
use crate::unix::spawn::spawn_detached;
use filemar_core::update::HttpsUrl;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long after its start a failed `xdg-open` is still the failure of opening: some desktops keep it running
/// until the application it started ends, and that application's own end is not ours to report.
const OPEN_FAILURE_TIME: Duration = Duration::from_secs(10);

/// Opens the file or folder `path` with its default application: the first of its type's applications, the one
/// "Open with" marks as the default (a terminal program in a terminal). Only without one, or when a program that
/// needs no terminal cannot be started, `xdg-open` decides.
pub(super) fn open(path: &Path) -> io::Result<()> {
    if path.symlink_metadata().is_err() {
        return Err(crate::PlatformError::NoSuchItem(path.to_path_buf()).into());
    }
    let open_by_tool = || {
        // The path's own bytes, so a name that is no UTF-8 still opens.
        let dir = path.parent().filter(|d| d.is_dir());
        open_with_tool(path.as_os_str(), dir)
    };
    match super::desktop_entry::apps_for(path).into_iter().next() {
        Some(AppInfo { name, start: AppStart::Entry(app), .. }) => match start_entry(path, &name, &app) {
            Err(_) if !app.terminal => open_by_tool(),
            result => result,
        },
        Some(AppInfo { start: AppStart::Bundle(_), .. }) | None => open_by_tool(),
    }
}

/// Opens the web address `url` in the default browser.
pub(super) fn open_url(url: &HttpsUrl) -> io::Result<()> {
    open_with_tool(OsStr::new(url.as_str()), None)
}

/// Starts `xdg-open`, else `gio open`, for `what` (a path or an address) in `dir`. Whether they found an
/// application shows only in their exit code, after this call returned: a failure goes to [`crate::failure`].
fn open_with_tool(what: &OsStr, dir: Option<&Path>) -> io::Result<()> {
    start_tool("xdg-open", &[what], what, dir).or_else(|_| start_tool("gio", &[OsStr::new("open"), what], what, dir))
}

fn start_tool(tool: &str, args: &[&OsStr], what: &OsStr, dir: Option<&Path>) -> io::Result<()> {
    let mut cmd = Command::new(tool);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn()?;
    let (started, what) = (Instant::now(), what.to_owned());
    std::thread::Builder::new().name("reap-child".into()).spawn(move || {
        let Ok(status) = child.wait() else { return };
        if let Some(why) = open_failure(status.code()).filter(|_| started.elapsed() < OPEN_FAILURE_TIME) {
            crate::common::report(crate::PlatformFailure::OpenFailed { what, why });
        }
    })?;
    Ok(())
}

/// Why opening failed, from the exit code of `xdg-open` (its manual: 2 no such file, 3 a tool is missing,
/// 4 the action failed – no application for the type is the usual one) or `gio open`. `None`: it worked.
fn open_failure(code: Option<i32>) -> Option<OpenFailure> {
    match code {
        Some(0) | None => None,
        Some(2) => Some(OpenFailure::NoSuchFile),
        Some(3 | 4) => Some(OpenFailure::NoApplication),
        Some(code) => Some(OpenFailure::Exit(code)),
    }
}

/// Starts `program` with `args` in `dir` (`None`: filemar's own); a program that cannot be started without arguments (a document, a URL)
/// is opened with its default application instead.
pub(super) fn launch(program: &OsStr, args: &[OsString], dir: Option<&Path>) -> io::Result<()> {
    match spawn_detached(program, args, dir) {
        Err(e) if args.is_empty() && matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied) => {
            spawn_detached("xdg-open", &[program], dir)
        }
        result => result,
    }
}

pub(super) fn open_with(path: &Path, app: &AppInfo) -> io::Result<()> {
    match &app.start {
        AppStart::Entry(entry) => start_entry(path, &app.name, entry),
        AppStart::Bundle(_) => Err(crate::common::unsupported()),
    }
}

/// Starts the application `app`, called `name`, with `path`.
fn start_entry(path: &Path, name: &str, app: &DesktopApp) -> io::Result<()> {
    let terminal = match app.terminal {
        true => Some(
            super::terminal::run_prefix().ok_or_else(|| io::Error::from(crate::PlatformError::NoTerminalEmulator))?,
        ),
        false => None,
    };
    let args = command_line(name, app, path, terminal);
    let (program, rest): (&OsString, _) =
        args.split_first().ok_or_else(|| io::Error::from(crate::PlatformError::DesktopEntryNoCommand))?;
    spawn_detached(program, rest, path.parent())
}
