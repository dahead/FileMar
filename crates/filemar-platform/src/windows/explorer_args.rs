//! Explorer's command line: the raw command line (Explorer splits at commas, not like the C runtime), shell folders
//! (`shell:Downloads`, `::{CLSID}`) and handing a command line filemar cannot show to explorer.exe.

use super::util::{ensure_com, wide};
use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use windows::Win32::System::Environment::GetCommandLineW;
use windows::Win32::UI::Shell::{GPFIDL_DEFAULT, ILFree, SHGetPathFromIDListEx, SHParseDisplayName};
use windows::core::PCWSTR;

/// The command line after the program name, unsplit.
pub fn raw_command_line() -> Option<String> {
    // SAFETY: the returned pointer is the process's NUL-terminated command line, valid for the process' lifetime.
    let line = unsafe { GetCommandLineW().to_string() }.ok()?;
    Some(after_program(&line).to_owned())
}

/// The arguments of `line`: the program name is quoted or ends at the first space.
fn after_program(line: &str) -> &str {
    let line = line.trim_start();
    let rest = match line.strip_prefix('"') {
        Some(quoted) => quoted.find('"').map_or("", |end| &quoted[end + 1..]),
        None => line.find([' ', '\t']).map_or("", |sp| &line[sp..]),
    };
    rest.trim()
}

/// The file system path of a shell location, `None` when it is no file system folder (Control Panel, …).
pub fn shell_folder(name: &str) -> Option<PathBuf> {
    ensure_com();
    let name = wide(name);
    let mut pidl = std::ptr::null_mut();
    // SAFETY: `name` is NUL-terminated and outlives the call; `pidl` receives a shell allocation freed below.
    unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None) }.ok()?;
    let mut buffer = vec![0u16; 32768];
    // SAFETY: `pidl` is valid (parsed above); the buffer length is passed along with it.
    let found = unsafe { SHGetPathFromIDListEx(pidl, &mut buffer, GPFIDL_DEFAULT) }.as_bool();
    // SAFETY: `pidl` came from `SHParseDisplayName` and is freed exactly once.
    unsafe { ILFree(Some(pidl)) };
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(0);
    (found && len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

/// Starts explorer.exe with the unchanged command line `raw`.
pub fn hand_off(raw: &str) -> io::Result<()> {
    let windir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    std::process::Command::new(windir.join("explorer.exe")).raw_arg(raw).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::after_program;

    #[test]
    fn program_name_is_skipped() {
        assert_eq!(after_program(r#""C:\a b\filemar.exe" /select,"C:\x y""#), r#"/select,"C:\x y""#);
        assert_eq!(after_program(r"filemar.exe C:\data"), r"C:\data");
        assert_eq!(after_program("filemar.exe"), "");
    }
}
