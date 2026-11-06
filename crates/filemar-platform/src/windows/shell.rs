//! Opening files through the shell: default application, "Open with" dialog, run as administrator.

use super::util::{ensure_com, wide, wide_path};
use crate::ParentWindow;
use std::io;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_NO_ASSOCIATION, HWND};
use windows::Win32::UI::Shell::{
    OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    SHOpenWithDialog, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

fn hwnd(parent: ParentWindow) -> HWND {
    HWND(parent.0 as *mut _)
}

fn execute(path: &Path, verb: Option<&str>, parent: ParentWindow) -> windows::core::Result<()> {
    execute_with(path, verb, None, parent)
}

fn execute_with(
    path: &Path,
    verb: Option<&str>,
    args: Option<&str>,
    parent: ParentWindow,
) -> windows::core::Result<()> {
    execute_in(path, verb, args, path.parent(), parent)
}

fn execute_in(
    path: &Path,
    verb: Option<&str>,
    args: Option<&str>,
    dir: Option<&Path>,
    parent: ParentWindow,
) -> windows::core::Result<()> {
    ensure_com();
    let file = wide_path(path);
    let verb = verb.map(wide);
    let params = args.map(wide);
    let dir = dir.map(wide_path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: hwnd(parent),
        lpVerb: verb.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: params.as_ref().map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}

/// Starts `program` (resolved on the `PATH` with `PATHEXT`, or a document / URL) through the shell.
pub fn launch(program: &str, args: &[String], dir: &Path, elevated: bool) -> io::Result<()> {
    let resolved = resolve_program(program);
    let line = args.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ");
    let verb = elevated.then_some("runas");
    let params = (!line.is_empty()).then_some(line.as_str());
    match execute_in(&resolved, verb, params, Some(dir), ParentWindow(0)) {
        Err(e) if !cancelled(&e) => Err(e.into()),
        _ => Ok(()),
    }
}

/// A program name without a folder, looked up on the `PATH` (`code` -> `…\code.cmd`); else unchanged.
fn resolve_program(program: &str) -> std::path::PathBuf {
    let path = Path::new(program);
    if program.contains(['\\', '/', ':']) {
        return path.to_path_buf();
    }
    let exts: Vec<String> = if path.extension().is_some() {
        vec![String::new()]
    } else {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let dirs = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&dirs) {
        for ext in &exts {
            let candidate = dir.join(format!("{program}{ext}"));
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    path.to_path_buf()
}

/// `program` (with extension) found in a folder of the `PATH`.
pub fn find_on_path(program: &str) -> Option<std::path::PathBuf> {
    let found = resolve_program(program);
    found.is_absolute().then_some(found)
}

/// Quotes one argument for a Windows command line (`CommandLineToArgvW` rules).
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    let mut out = String::from('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

fn cancelled(e: &windows::core::Error) -> bool {
    e.code() == ERROR_CANCELLED.to_hresult()
}

pub fn open(path: &Path, parent: ParentWindow) -> io::Result<()> {
    match execute(path, None, parent) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_NO_ASSOCIATION.to_hresult() => open_with_dialog(path, parent),
        Err(e) if cancelled(&e) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub fn run_as_admin(path: &Path, parent: ParentWindow) -> io::Result<()> {
    match execute(path, Some("runas"), parent) {
        Err(e) if !cancelled(&e) => Err(e.into()),
        _ => Ok(()), // started, or the UAC prompt was declined
    }
}

/// Starts `exe` elevated (UAC prompt); `Ok(false)` when the prompt was declined.
pub fn run_elevated(exe: &Path, args: &str) -> io::Result<bool> {
    match execute_with(exe, Some("runas"), Some(args), ParentWindow(0)) {
        Ok(()) => Ok(true),
        Err(e) if cancelled(&e) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Starts `exe` as another user (the system's credential prompt).
pub fn run_as_user(exe: &Path) -> io::Result<()> {
    match execute(exe, Some("runasuser"), ParentWindow(0)) {
        Err(e) if !cancelled(&e) => Err(e.into()),
        _ => Ok(()),
    }
}

/// Whether the process token is elevated.
pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = HANDLE::default();
    // SAFETY: plain calls with valid out parameters; the token handle is closed again.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// The system "Open with" dialog; it also starts the chosen application.
pub fn open_with_dialog(path: &Path, parent: ParentWindow) -> io::Result<()> {
    ensure_com();
    let file = wide_path(path);
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
    };
    match unsafe { SHOpenWithDialog(Some(hwnd(parent)), &info) } {
        Err(e) if !cancelled(&e) => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_missing_file_fails() {
        let missing = std::env::temp_dir().join("filemar-does-not-exist-4711.txt");
        assert!(open(&missing, ParentWindow::default()).is_err());
    }
}
