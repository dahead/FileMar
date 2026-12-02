//! Shell links (`.lnk`, "Create shortcut") and "Open in terminal" (Windows Terminal, else PowerShell).

use super::util::ensure_com;
use crate::windows::util::WinIo;
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

/// Writes the shell link `link` (a `.lnk` file) pointing to `target`. Blocking: call it from a worker.
pub(super) fn create_shortcut(target: &Path, link: &Path) -> io::Result<()> {
    ensure_com();
    // SAFETY: plain COM calls on interfaces created here; the strings outlive the calls.
    unsafe {
        let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).io()?;
        shell_link.SetPath(&HSTRING::from(target.as_os_str())).io()?;
        if let Some(dir) = target.parent() {
            shell_link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str())).io()?;
        }
        let file: IPersistFile = shell_link.cast().io()?;
        file.Save(&HSTRING::from(link.as_os_str()), true).io()?;
    }
    Ok(())
}

/// The target of the shell link `link` (environment variables expanded); `None` if it cannot be read or points to
/// no file system path (a link to a virtual item). Blocking: call it from a worker.
pub(super) fn shortcut_target(link: &Path) -> Option<PathBuf> {
    ensure_com();
    let mut buf = [0u16; 1024];
    // SAFETY: plain COM calls on interfaces created here; `buf` outlives the call and its length is passed.
    unsafe {
        let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = shell_link.cast().ok()?;
        file.Load(&HSTRING::from(link.as_os_str()), STGM_READ).ok()?;
        // Flags 0: the path with environment variables expanded (not SLGP_RAWPATH).
        shell_link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

/// Opens Windows Terminal in `dir`, or PowerShell where it is not installed.
pub(super) fn open_terminal(dir: &Path) -> io::Result<()> {
    let dir_arg = dir.to_string_lossy().into_owned();
    use std::ffi::OsStr;
    if super::shell::find_on_path("wt.exe").is_some() {
        return super::shell::launch(OsStr::new("wt.exe"), &["-d".into(), dir_arg], Some(dir), false).map(drop);
    }
    super::shell::launch(OsStr::new("powershell.exe"), &["-NoExit".into()], Some(dir), false).map(drop)
}

/// A symbolic link to a file or folder. Without Developer Mode or elevation Windows refuses
/// (`ERROR_PRIVILEGE_NOT_HELD`); the error then tells the user how to allow it.
pub(super) fn create_symlink(target: &Path, link: &Path) -> io::Result<()> {
    let result = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    result.map_err(symlink_error)
}

/// The error of creating a symbolic link, with the way out when Windows refuses for lack of the privilege.
pub(crate) fn symlink_error(e: io::Error) -> io::Error {
    const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
    if e.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) {
        io::Error::new(e.kind(), filemar_i18n::t("platform.windows_creates_symbolic_links"))
    } else {
        e
    }
}
