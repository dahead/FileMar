//! Opening files through the shell: default application, "Open with" dialog, run as administrator.

use super::util::{ShellPath, WideString, ensure_com};
use crate::types::{ParentWindow, Started};
use crate::windows::util::WinIo;
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_NO_ASSOCIATION, HWND, WIN32_ERROR};
use windows::Win32::UI::Shell::{
    OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    SHOpenWithDialog, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

/// The window handle of `parent`; null for none.
pub(super) fn hwnd(parent: Option<ParentWindow>) -> HWND {
    parent.map_or_else(HWND::default, |p| HWND(p.0.get() as *mut _))
}

fn execute(path: &Path, verb: Option<&str>, parent: Option<ParentWindow>) -> io::Result<()> {
    execute_in(path, verb, None, path.parent(), parent)
}

fn execute_in(
    path: &Path,
    verb: Option<&str>,
    args: Option<&str>,
    dir: Option<&Path>,
    parent: Option<ParentWindow>,
) -> io::Result<()> {
    ensure_com();
    let file = ShellPath::new(path)?;
    let verb = verb.map(WideString::new).transpose()?;
    let params = args.map(WideString::new).transpose()?;
    let dir = dir.map(ShellPath::new).transpose()?;
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: hwnd(parent),
        lpVerb: verb.as_ref().map_or(PCWSTR::null(), |v| v.as_pcwstr()),
        lpFile: file.as_pcwstr(),
        lpParameters: params.as_ref().map_or(PCWSTR::null(), |p| p.as_pcwstr()),
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| d.as_pcwstr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` has its size set, and every string it points to is a `ShellPath` or `WideString` that
    // outlives the call.
    unsafe { ShellExecuteExW(&mut info) }.io()
}

/// Starts `program` (resolved on the `PATH` with `PATHEXT`, or a document / URL) through the shell in `dir`
/// (`None`: filemar's own folder); `elevated` asks for administrator rights.
pub(super) fn launch(program: &OsStr, args: &[String], dir: Option<&Path>, elevated: bool) -> io::Result<Started> {
    let resolved = resolve_program(program);
    start(&resolved, elevated.then_some("runas"), args, dir)
}

/// Starts `exe` as another user (the system's credential prompt) in `dir`, without looking it up on the `PATH`.
pub(super) fn run_as_user(exe: &Path, args: &[String], dir: Option<&Path>) -> io::Result<Started> {
    start(exe, Some("runasuser"), args, dir)
}

/// Starts `program` with `verb` and `args` in `dir`; [`Started::Declined`] when the user declined the prompt.
fn start(program: &Path, verb: Option<&str>, args: &[String], dir: Option<&Path>) -> io::Result<Started> {
    // A batch file (`code` is `code.cmd`) is run by cmd.exe, which needs other quoting than a program.
    let line = filemar_core::command_line::windows_line(program, args)?;
    let params = (!line.is_empty()).then_some(line.as_str());
    match execute_in(program, verb, params, dir, None) {
        Ok(()) => Ok(Started::Running),
        Err(e) if cancelled(&e) => Ok(Started::Declined),
        Err(e) => Err(e),
    }
}

/// A program name without a folder, looked up on the `PATH` (`code` -> `…\code.cmd`); else unchanged.
fn resolve_program(program: &OsStr) -> std::path::PathBuf {
    let path = Path::new(program);
    if program.as_encoded_bytes().iter().any(|b| matches!(b, b'\\' | b'/' | b':')) {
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
            let mut name = program.to_owned();
            name.push(ext);
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    path.to_path_buf()
}

/// `program` (with extension) found in a folder of the `PATH`.
pub(crate) fn find_on_path(program: &str) -> Option<std::path::PathBuf> {
    let found = resolve_program(OsStr::new(program));
    found.is_absolute().then_some(found)
}

fn failed_with(e: &io::Error, code: WIN32_ERROR) -> bool {
    e.raw_os_error() == Some(code.0 as i32)
}

fn cancelled(e: &io::Error) -> bool {
    failed_with(e, ERROR_CANCELLED)
}

pub(super) fn open(path: &Path, parent: Option<ParentWindow>) -> io::Result<()> {
    match execute(path, None, parent) {
        Ok(()) => Ok(()),
        Err(e) if failed_with(&e, ERROR_NO_ASSOCIATION) => open_with_dialog(path, parent),
        Err(e) if cancelled(&e) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Opens the web address `url` in the default browser.
pub(super) fn open_url(url: &filemar_core::update::HttpsUrl) -> io::Result<()> {
    match execute_in(Path::new(url.as_str()), None, None, None, None) {
        Err(e) if !cancelled(&e) => Err(e),
        _ => Ok(()),
    }
}

pub(super) fn run_as_admin(path: &Path, parent: Option<ParentWindow>) -> io::Result<()> {
    match execute(path, Some("runas"), parent) {
        Err(e) if !cancelled(&e) => Err(e),
        _ => Ok(()), // started, or the UAC prompt was declined
    }
}

/// Whether the process token is elevated.
pub(super) fn is_elevated() -> bool {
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
pub(super) fn open_with_dialog(path: &Path, parent: Option<ParentWindow>) -> io::Result<()> {
    ensure_com();
    let file = ShellPath::new(path)?;
    let info = OPENASINFO {
        pcszFile: file.as_pcwstr(),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
    };
    // SAFETY: `file` is a `ShellPath` and outlives the call; COM is initialized on this thread.
    match unsafe { SHOpenWithDialog(Some(hwnd(parent)), &info) }.io() {
        Err(e) if !cancelled(&e) => Err(e),
        _ => Ok(()),
    }
}
