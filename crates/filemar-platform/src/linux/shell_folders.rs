//! Explorer's shell folder names (`shell:Downloads`) on Linux: the home folder and the matching XDG user folders.

use super::user_dirs::{self, XdgUserDir};
use super::xdg;
use std::path::PathBuf;

/// The folder of a `shell:` name, `None` for names without a folder here (and for `::{CLSID}`).
pub(super) fn shell_folder(name: &str) -> Option<PathBuf> {
    let name = name.get(..6).filter(|s| s.eq_ignore_ascii_case("shell:")).map(|_| &name[6..])?;
    let home = xdg::home();
    if matches!(name.to_ascii_lowercase().as_str(), "profile" | "userprofiles" | "usersfilesfolder") {
        return Some(home);
    }
    let dir = XdgUserDir::of_shell_name(name)?;
    user_dirs::read(&home).into_iter().find(|(d, _)| *d == dir).map(|(_, path)| path)
}
