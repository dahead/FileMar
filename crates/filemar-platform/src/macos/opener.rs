//! Opening files, folders and web addresses with macOS' own `open`, which knows the default applications.

use crate::common::report;
use crate::unix::spawn::spawn_detached;
use crate::{OpenFailure, PlatformError, PlatformFailure};
use filemar_core::update::HttpsUrl;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

pub(super) const OPEN: &str = "/usr/bin/open";
/// The option of `open` that names the application to open something with.
pub(super) const WITH_APPLICATION: &str = "-a";
/// The terminal every Mac has.
const TERMINAL: &str = "Terminal";

/// Opens the file or folder `path` with its default application.
pub(super) fn open(path: &Path) -> io::Result<()> {
    if path.symlink_metadata().is_err() {
        return Err(PlatformError::NoSuchItem(path.to_path_buf()).into());
    }
    start_open(&[], path.as_os_str())
}

/// Opens the web address `url` in the default browser.
pub(super) fn open_url(url: &HttpsUrl) -> io::Result<()> {
    start_open(&[], OsStr::new(url.as_str()))
}

/// Opens a terminal window in the folder `dir`.
pub(super) fn open_terminal(dir: &Path) -> io::Result<()> {
    open_with(dir, Path::new(TERMINAL))
}

/// Opens `path` with the application `app` (its folder, or its name alone).
pub(super) fn open_with(path: &Path, app: &Path) -> io::Result<()> {
    start_open(&[OsStr::new(WITH_APPLICATION), app.as_os_str()], path.as_os_str())
}

/// Starts `program` with `args` in `dir` (`None`: filemar's own); what cannot be started without arguments (a
/// document, a URL, an application's folder) is opened instead.
pub(super) fn launch(program: &OsStr, args: &[OsString], dir: Option<&Path>) -> io::Result<()> {
    match spawn_detached(program, args, dir) {
        Err(e) if args.is_empty() && matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied) => {
            start_open(&[], program)
        }
        result => result,
    }
}

/// Runs `open` with `options` for `what` (a path or an address). Whether it found an application shows only in its
/// exit code, after this call returned: a failure is reported to the user then.
fn start_open(options: &[&OsStr], what: &OsStr) -> io::Result<()> {
    let mut command = Command::new(OPEN);
    command.args(options).arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn()?;
    let what = what.to_owned();
    std::thread::Builder::new().name("reap-child".into()).spawn(move || {
        let Ok(status) = child.wait() else { return };
        if let Some(code) = status.code().filter(|&code| code != 0) {
            report(PlatformFailure::OpenFailed { what, why: OpenFailure::Exit(code) });
        }
    })?;
    Ok(())
}
