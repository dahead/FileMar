//! Programs that can open a folder, offered in the settings for "Open with ▸" on folders: Explorer, the terminals
//! and editors that are installed (found in the Windows folder or on the `PATH`).

use filemar_core::copy_path::PathStyle;
use filemar_core::folder_apps::FolderApp;
use filemar_core::program::{ArgTemplate, Program};
use filemar_i18n::{t, tr_mark};
use std::path::{Path, PathBuf};

/// What a known program is called: its product name, or a message id where Windows names it in the user's language.
#[derive(Clone, Copy)]
enum Name {
    Product(&'static str),
    Worded(&'static str),
}

/// Name, program file, arguments (`{path}` is the folder; a shell starts in it by itself).
const KNOWN: [(Name, &str, &str); 6] = [
    (Name::Worded(tr_mark!("platform.file_explorer")), "explorer.exe", "{path}"),
    (Name::Product("Windows Terminal"), "wt.exe", "-d {path}"),
    (Name::Product("PowerShell"), "pwsh.exe", "-NoExit"),
    (Name::Product("Windows PowerShell"), "powershell.exe", "-NoExit"),
    (Name::Worded(tr_mark!("terminal.command_prompt")), "cmd.exe", ""),
    (Name::Product("Visual Studio Code"), "code.cmd", "{path}"),
];

/// The programs found, named in the current language (called by the settings page, after the language is set).
pub(super) fn find() -> Vec<FolderApp> {
    KNOWN
        .iter()
        .filter_map(|&(name, file, arguments)| {
            let program = Program::new(&locate(file)?.to_string_lossy())?;
            let name = match name {
                Name::Product(name) => name,
                Name::Worded(id) => t(id),
            };
            Some(FolderApp::new(name.to_owned(), Some(program), ArgTemplate::parse(arguments, PathStyle::Windows)))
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
