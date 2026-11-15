//! Opening files: `xdg-open` (follows the desktop's defaults), or a chosen application from a desktop entry.

use super::desktop_entry::command_line;
use crate::AppInfo;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Starts a program without waiting for it; a background thread reaps it when it exits.
pub(super) fn spawn_detached(program: &str, args: &[String], dir: Option<&Path>) -> io::Result<()> {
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
    let arg = vec![path.to_string_lossy().into_owned()];
    open_with_tool("xdg-open", &arg, path).or_else(|_| {
        let gio = vec!["open".to_owned(), arg[0].clone()];
        open_with_tool("gio", &gio, path)
    })
}

/// Starts `xdg-open` or `gio open` for `path`. Whether they found an application shows only in their exit code,
/// after this call returned: a failure goes to [`crate::failure`].
fn open_with_tool(tool: &str, args: &[String], path: &Path) -> io::Result<()> {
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

/// Starts `program` with `args` in `dir`; a program that cannot be started without arguments (a document, a URL)
/// is opened with its default application instead.
pub fn launch(program: &str, args: &[String], dir: &Path) -> io::Result<()> {
    match spawn_detached(program, args, Some(dir)) {
        Err(e) if args.is_empty() && matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied) => {
            spawn_detached("xdg-open", &[program.to_owned()], Some(dir))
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
    let (program, rest) = args
        .split_first()
        .ok_or_else(|| io::Error::other(filemar_core::i18n::t("platform.desktop_entry_no_command")))?;
    spawn_detached(program, rest, path.parent())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_with_runs_the_command() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("in.txt");
        std::fs::write(&file, "x").unwrap();
        let out = dir.path().join("out.txt");
        let app = AppInfo {
            id: "t.desktop".into(),
            name: "T".into(),
            exec: format!("cp %f {}", out.display()),
            icon: None,
            is_default: true,
            terminal: false,
        };
        open_with(&file, &app).unwrap();
        for _ in 0..100 {
            if out.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("command did not run");
    }

    /// The exit code of `xdg-open` was never read: "no application for this type" showed nothing.
    #[test]
    fn the_exit_code_of_the_opener_tells_whether_it_worked() {
        assert_eq!(open_failure(Some(0)), None);
        assert_eq!(open_failure(None), None, "ended by a signal: not a failure of opening");
        assert!(open_failure(Some(4)).is_some_and(|reason| reason.contains("application")));
        assert!(open_failure(Some(1)).is_some_and(|reason| reason.contains('1')));
    }

    #[test]
    fn open_missing_file_fails() {
        assert!(open(Path::new("/nonexistent/filemar-4711")).is_err());
    }
}
