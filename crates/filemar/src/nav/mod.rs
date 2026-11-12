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

/// A typed path: `~` is the home folder, a relative path is relative to the shown folder, quotes are dropped.
pub fn expand(text: &str, folder: &Path) -> PathBuf {
    let text = text.trim().trim_matches('"');
    let path = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let home = std::env::home_dir().unwrap_or_default();
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(text),
    };
    if path.is_absolute() { path } else { folder.join(path) }
}

/// "Back  Alt+Left" from the command registry.
pub fn tooltip(label: &str, cmd: crate::commands::Cmd) -> String {
    tooltip_in(label, cmd, false)
}

/// [`tooltip`] for a command whose keys the second list takes while it is shown (`second`): "Refresh  F5".
pub fn tooltip_in(label: &str, cmd: crate::commands::Cmd, second: bool) -> String {
    match crate::commands::Command::get(cmd).shortcut_label_in(second) {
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
    fn tilde_is_the_home_folder() {
        let home = std::env::home_dir().unwrap_or_default();
        assert_eq!(expand("~/x", Path::new("/data")), home.join("x"));
    }
}
