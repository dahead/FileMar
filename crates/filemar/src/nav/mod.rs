//! The navigation bar below the tabs: back, forward and up buttons (a right click or holding back / forward lists the
//! history), the address bar and refresh. The address bar shows the folder as breadcrumbs ([`crumbs`]) with a
//! subfolder picker behind every chevron ([`picker`]); a click on its free space (or Ctrl+L) turns it into a text
//! field that completes folder names ([`complete`]). The drop-down at its right end lists recent folders. The window
//! draws it (`app/nav_bar.rs`); this module holds its state and logic.
#![allow(clippy::partial_pub_fields, reason = "migrated in M6")]

pub(crate) mod complete;
pub(crate) mod crumbs;
pub(crate) mod picker;
pub(crate) mod typed;

use crate::widgets::TextInput;
use filemar_fs::path::{Place, PlaceKind};
use gpui::{Entity, Subscription};
use std::path::{Path, PathBuf};

/// What the bar asks of the window.
#[derive(Clone, Debug)]
pub(crate) enum NavAction {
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
pub(crate) struct Edit {
    pub(crate) input: Entity<TextInput>,
    #[expect(dead_code, reason = "held to keep the subscription alive")]
    pub(crate) subscription: Subscription,
    pub(crate) completion: complete::Completion,
    /// The further paths of a paste of several lines: Enter opens them in new tabs behind the current one.
    pub(crate) more: Vec<String>,
    /// Lines under the field while it holds the text they were written for: what a paste replaced, or why Enter
    /// went nowhere.
    pub(crate) note: Option<Note>,
    /// Enter was pressed and the addresses are being checked on a worker.
    pub(crate) checking: bool,
}

impl Edit {
    pub(crate) fn new(input: Entity<TextInput>, subscription: Subscription) -> Self {
        Edit { input, subscription, completion: Default::default(), more: Vec::new(), note: None, checking: false }
    }

    /// The note to show for the field's text `text`.
    pub(crate) fn note_for(&self, text: &str) -> Option<&Note> {
        self.note.as_ref().filter(|n| n.text == text)
    }
}

/// Lines under the address field, shown while the field holds `text`.
pub(crate) struct Note {
    pub(crate) text: String,
    pub(crate) lines: Vec<String>,
    pub(crate) error: bool,
}

#[derive(Default)]
pub(crate) struct NavBar {
    pub(crate) edit: Option<Edit>,
    pub(crate) crumbs: crumbs::Crumbs,
    pub(crate) picker: picker::Picker,
    /// Back or forward held down: opens its history menu once the press lasts `metrics::LONG_PRESS`.
    pub(crate) hold: Option<gpui::Task<()>>,
    /// The held button opened its history menu: the release is no click on it.
    pub(crate) held: bool,
}

impl NavBar {
    /// The address is being typed.
    pub(crate) fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Back to the breadcrumbs without going anywhere.
    pub(crate) fn end_edit(&mut self) {
        self.edit = None;
    }
}

/// The folder as text in the address bar: "This PC" by its name (typed back, it is the virtual folder again) and
/// the trash by its name when only shown (`typed`: the text a click starts editing), other paths as they are.
pub(crate) fn address_text(folder: &Place, typed: bool) -> std::borrow::Cow<'_, str> {
    match folder.kind() {
        PlaceKind::ThisPc => filemar_i18n::t("common.this_pc").into(),
        PlaceKind::Trash if !typed => filemar_i18n::t(filemar_platform::current().capabilities().trash_name).into(),
        PlaceKind::Jobs if !typed => filemar_i18n::t("jobs.title").into(),
        PlaceKind::Compare(id) if !typed => filemar_i18n::tf!("compare.tab_title", id).into(),
        _ => folder.path().to_string_lossy(),
    }
}

/// A typed path: `~` is the home folder, a relative path is relative to the shown folder, quotes are dropped.
/// "This PC" (also translated) is the virtual folder of the drives; virtual folder paths (`::Trash`) stay as typed.
pub(crate) fn expand(text: &str, folder: &Path) -> PathBuf {
    let text = text.trim().trim_matches('"');
    let this_pc = filemar_i18n::t("common.this_pc");
    if text.eq_ignore_ascii_case("This PC") || text.to_lowercase() == this_pc.to_lowercase() {
        return Place::this_pc().into_path();
    }
    if crate::archive::kind_of(Path::new(text)).is_virtual() {
        return PathBuf::from(text);
    }
    if let Some(remote) = filemar_fs::server::RemotePath::parse_str(text) {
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
pub(crate) fn tooltip(label: &str, cmd: crate::commands::Cmd, cx: &gpui::App) -> String {
    match crate::commands::keymap::shortcut_label(cmd, cx) {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}
