//! Opening files: `xdg-open` (follows the desktop's defaults), or a chosen application from a desktop entry.

use super::desktop_entry::command_line;
use crate::AppInfo;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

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

pub fn open(path: &Path) -> io::Result<()> {
    if path.symlink_metadata().is_err() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} does not exist", path.display())));
    }
    let arg = vec![path.to_string_lossy().into_owned()];
    spawn_detached("xdg-open", &arg, path.parent()).or_else(|_| {
        let gio = vec!["open".to_owned(), arg[0].clone()];
        spawn_detached("gio", &gio, path.parent())
    })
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
    let args = command_line(app, path);
    let (program, rest) = args.split_first().ok_or_else(|| io::Error::other("empty Exec line"))?;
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

    #[test]
    fn open_missing_file_fails() {
        assert!(open(Path::new("/nonexistent/filemar-4711")).is_err());
    }
}
