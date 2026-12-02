//! Programs that can open a folder, offered in the settings for "Open with ▸" on folders: Explorer, the terminals
//! and editors that are installed (found in the Windows folder or on the `PATH`).

use crate::types::FolderProgram;
use std::path::{Path, PathBuf};

/// Name, program file, arguments (`{path}` is the folder; a shell starts in it by itself).
const KNOWN: [(&str, &str, &str); 6] = [
    ("File Explorer", "explorer.exe", "{path}"),
    ("Windows Terminal", "wt.exe", "-d {path}"),
    ("PowerShell", "pwsh.exe", "-NoExit"),
    ("Windows PowerShell", "powershell.exe", "-NoExit"),
    ("Command Prompt", "cmd.exe", ""),
    ("Visual Studio Code", "code.cmd", "{path}"),
];

pub(super) fn find() -> Vec<FolderProgram> {
    KNOWN
        .iter()
        .filter_map(|&(name, file, arguments)| {
            let program = locate(file)?;
            Some(FolderProgram {
                name: name.to_owned(),
                program: program.to_string_lossy().into_owned(),
                arguments: arguments.to_owned(),
            })
        })
        .collect()
}

/// `file` in the Windows folder, its `System32` and PowerShell folders, the user's app aliases or on the `PATH`.
fn locate(file: &str) -> Option<PathBuf> {
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut dirs = vec![windir.clone(), windir.join("System32"), windir.join(r"System32\WindowsPowerShell\v1.0")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(Path::new(&local).join(r"Microsoft\WindowsApps"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.into_iter().map(|d| d.join(file)).find(|p| p.is_file())
}
