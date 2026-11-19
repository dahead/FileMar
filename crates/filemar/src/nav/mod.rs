//! The navigation bar below the tabs: back, forward and up buttons (a right click lists the history), the address
//! bar and refresh. The address bar shows the folder as breadcrumbs ([`crumbs`]) with a subfolder picker behind
//! every chevron ([`picker`]); a click on its free space (or Ctrl+L) turns it into a text field that completes
//! folder names ([`complete`]). The drop-down at its right end lists recent folders. The window draws it
//! (`app/nav_bar.rs`); this module holds its state and logic.

pub mod complete;
pub mod crumbs;
pub mod picker;

use crate::widgets::TextInput;
use gpui::{Entity, Subscription};
use std::path::{Path, PathBuf};

/// What the bar asks of the window.
#[derive(Clone, Debug)]
pub enum NavAction {
    Back,
    Forward,
    /// Jump this many steps back (`true`) or forward in the history (history menus).
    HistoryJump(bool, usize),
    Up,
    Refresh,
    Go(PathBuf),
    GoNewTab(PathBuf),
}

/// The address being typed.
pub struct Edit {
    pub input: Entity<TextInput>,
    #[expect(dead_code, reason = "held to keep the subscription alive")]
    pub subscription: Subscription,
    pub completion: complete::Completion,
}

#[derive(Default)]
pub struct NavBar {
    pub edit: Option<Edit>,
    pub crumbs: crumbs::Crumbs,
    pub picker: picker::Picker,
}

impl NavBar {
    /// The address is being typed.
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Back to the breadcrumbs without going anywhere.
    pub fn end_edit(&mut self) {
        self.edit = None;
    }
}

/// The folder as text in the address bar: "This PC" by its name (typed back, it is the virtual folder again) and
/// the trash by its name when only shown (`typed`: the text a click starts editing), other paths as they are.
pub fn address_text(folder: &Path, typed: bool) -> std::borrow::Cow<'_, str> {
    use filemar_core::virtual_folder;
    if virtual_folder::is_this_pc(folder) {
        filemar_core::i18n::t("common.this_pc").into()
    } else if !typed && virtual_folder::is_trash(folder) {
        filemar_core::i18n::t(filemar_platform::current().capabilities().trash_name).into()
    } else if !typed && virtual_folder::is_jobs(folder) {
        filemar_core::i18n::t("jobs.title").into()
    } else if let Some(id) = virtual_folder::compare_job(folder).filter(|_| !typed) {
        filemar_core::tf!("compare.tab_title", id).into()
    } else {
        folder.to_string_lossy()
    }
}

/// A typed path: `~` is the home folder, a relative path is relative to the shown folder, quotes are dropped.
/// "This PC" (also translated) is the virtual folder of the drives; virtual folder paths (`::Trash`) stay as typed.
pub fn expand(text: &str, folder: &Path) -> PathBuf {
    use filemar_core::virtual_folder::{THIS_PC, is_virtual};
    let text = text.trim().trim_matches('"');
    let this_pc = filemar_core::i18n::t("common.this_pc");
    if text.eq_ignore_ascii_case("This PC") || text.to_lowercase() == this_pc.to_lowercase() {
        return PathBuf::from(THIS_PC);
    }
    if is_virtual(Path::new(text)) {
        return PathBuf::from(text);
    }
    if let Some(remote) = filemar_core::remote::RemotePath::parse_str(text) {
        return remote.to_path();
    }
    let path = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let home = std::env::home_dir().unwrap_or_default();
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(text),
    };
    if path.is_absolute() { path } else { folder.join(path) }
}

/// A typed path that names a file: its folder and its name (the folder is shown with the file selected). `None` for
/// folders, virtual folders and paths that do not exist. Blocking (the path may be on a slow drive): call it from a
/// worker.
pub fn file_target(path: &Path) -> Option<(PathBuf, String)> {
    if let Some(remote) = filemar_core::remote::RemotePath::parse(path) {
        use filemar_core::remote::RemoteHub as _;
        let fs = filemar_remote::hub().connect(&remote.server).ok()?;
        let parent = remote.parent().filter(|_| fs.stat(&remote.path).is_ok_and(|m| !m.is_dir()))?;
        return Some((parent.to_path(), remote.name().to_owned()));
    }
    if filemar_core::virtual_folder::is_virtual(path) || !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some((path.parent()?.to_path_buf(), name))
}

/// "Back  Alt+Left" from the command registry.
pub fn tooltip(label: &str, cmd: crate::commands::Cmd) -> String {
    match crate::commands::Command::get(cmd).shortcut_label() {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::expand;
    use std::path::Path;

    #[test]
    fn relative_paths_start_at_the_shown_folder() {
        assert_eq!(expand("sub", Path::new("/data")), Path::new("/data/sub"));
    }

    #[test]
    fn quotes_are_dropped() {
        assert_eq!(expand("\"/tmp\"", Path::new("/data")), Path::new("/tmp"));
    }

    #[test]
    fn this_pc_is_the_virtual_folder_not_a_subfolder() {
        let this_pc = Path::new(filemar_core::virtual_folder::THIS_PC);
        assert_eq!(expand("This PC", Path::new("/data")), this_pc);
        assert_eq!(expand(" this pc ", Path::new("/data")), this_pc);
        assert_eq!(expand("::ThisPC", this_pc), this_pc);
    }

    #[test]
    fn virtual_folder_paths_stay_as_typed() {
        assert_eq!(expand("::Trash", Path::new("/data")), Path::new("::Trash"));
    }

    #[test]
    fn a_file_path_leads_to_its_folder_with_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(super::file_target(&file), Some((dir.path().to_path_buf(), "notes.txt".to_owned())));
        assert_eq!(super::file_target(dir.path()), None);
        assert_eq!(super::file_target(&dir.path().join("missing.txt")), None);
    }

    #[test]
    fn tilde_is_the_home_folder() {
        let home = std::env::home_dir().unwrap_or_default();
        assert_eq!(expand("~/x", Path::new("/data")), home.join("x"));
    }
}
