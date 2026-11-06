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
    ensure_com();
    let file = wide_path(path);
    let verb = verb.map(wide);
    let dir = path.parent().map(wide_path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: hwnd(parent),
        lpVerb: verb.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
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
