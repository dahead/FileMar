//! The navigation bar below the tabs: back, forward and up buttons (a right click or holding back / forward lists the
//! history), the address bar and refresh. The address bar shows the folder as breadcrumbs ([`crumbs`]) with a
//! subfolder picker behind every chevron ([`picker`]); a click on its free space (or Ctrl+L) turns it into a text
//! field that completes folder names ([`complete`]). The drop-down at its right end lists recent folders. The window
//! draws it (`app/nav_bar.rs`); this module holds its state and logic.

pub mod complete;
pub mod crumbs;
pub mod picker;
pub mod typed;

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
    /// The further paths of a paste of several lines: Enter opens them in new tabs behind the current one.
    pub more: Vec<String>,
    /// Lines under the field while it holds the text they were written for: what a paste replaced, or why Enter
    /// went nowhere.
    pub note: Option<Note>,
    /// Enter was pressed and the addresses are being checked on a worker.
    pub checking: bool,
}

impl Edit {
    pub fn new(input: Entity<TextInput>, subscription: Subscription) -> Self {
        Edit { input, subscription, completion: Default::default(), more: Vec::new(), note: None, checking: false }
    }

    /// The note to show for the field's text `text`.
    pub fn note_for(&self, text: &str) -> Option<&Note> {
        self.note.as_ref().filter(|n| n.text == text)
    }
}

/// Lines under the address field, shown while the field holds `text`.
pub struct Note {
    pub text: String,
    pub lines: Vec<String>,
    pub error: bool,
}

#[derive(Default)]
pub struct NavBar {
    pub edit: Option<Edit>,
    pub crumbs: crumbs::Crumbs,
    pub picker: picker::Picker,
    /// Back or forward held down: opens its history menu once the press lasts `metrics::LONG_PRESS`.
    pub hold: Option<gpui::Task<()>>,
    /// The held button opened its history menu: the release is no click on it.
    pub held: bool,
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

/// "Back  Alt+Left" from the command registry.
pub fn tooltip(label: &str, cmd: crate::commands::Cmd) -> String {
    match crate::commands::Command::get(cmd).shortcut_label() {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}
