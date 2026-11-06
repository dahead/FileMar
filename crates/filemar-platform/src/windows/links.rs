//! Shell links (`.lnk`, "Create shortcut") and "Open in terminal" (Windows Terminal, else PowerShell).

use super::util::ensure_com;
use std::io;
use std::path::Path;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

/// Writes the shell link `link` (a `.lnk` file) pointing to `target`. Blocking: call it from a worker.
pub fn create_shortcut(target: &Path, link: &Path) -> io::Result<()> {
    ensure_com();
    // SAFETY: plain COM calls on interfaces created here; the strings outlive the calls.
    unsafe {
        let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell_link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            shell_link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        let file: IPersistFile = shell_link.cast()?;
        file.Save(&HSTRING::from(link.as_os_str()), true)?;
    }
    Ok(())
}

/// Opens Windows Terminal in `dir`, or PowerShell where it is not installed.
pub fn open_terminal(dir: &Path) -> io::Result<()> {
    let dir_arg = dir.to_string_lossy().into_owned();
    if super::shell::find_on_path("wt.exe").is_some() {
        return super::shell::launch("wt.exe", &["-d".into(), dir_arg], dir, false);
    }
    super::shell::launch("powershell.exe", &["-NoExit".into()], dir, false)
}
