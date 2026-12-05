//! The navigation bar's state: the address being typed, the breadcrumbs, the subfolder pickers and back / forward
//! held down; with the address as text and the buttons' tooltips.

use super::complete;
use super::crumbs::Crumbs;
use super::picker::Picker;
use crate::widgets::TextInput;
use filemar_core::navigation::HistoryDirection;
use filemar_fs::path::{Place, PlaceText};
use filemar_fs::search::SavedSearch;
use gpui::{Entity, Subscription};
use std::path::PathBuf;

/// What the bar asks of the window.
#[derive(Clone, Debug)]
pub(crate) enum NavAction {
    /// Jump this many steps back or forward in the history (the buttons one, their history menus more).
    History(HistoryDirection, usize),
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
    edit: Option<Edit>,
    crumbs: Crumbs,
    picker: Picker,
    /// Back or forward held down: opens its history menu once the press lasts `metrics::LONG_PRESS`.
    hold: Option<gpui::Task<()>>,
    /// The held button opened its history menu: the release is no click on it.
    held: bool,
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

    /// The address being typed.
    pub(crate) fn edit(&self) -> Option<&Edit> {
        self.edit.as_ref()
    }

    pub(crate) fn edit_mut(&mut self) -> Option<&mut Edit> {
        self.edit.as_mut()
    }

    /// The address bar becomes the text field `edit`.
    pub(crate) fn start_edit(&mut self, edit: Edit) {
        self.edit = Some(edit);
    }

    pub(crate) fn crumbs(&self) -> &Crumbs {
        &self.crumbs
    }

    pub(crate) fn crumbs_mut(&mut self) -> &mut Crumbs {
        &mut self.crumbs
    }

    /// The subfolder pickers behind the chevrons.
    pub(crate) fn picker(&self) -> &Picker {
        &self.picker
    }

    pub(crate) fn picker_mut(&mut self) -> &mut Picker {
        &mut self.picker
    }

    /// Back or forward is pressed; `hold` opens its history menu once the press lasts long enough.
    pub(crate) fn start_hold(&mut self, hold: gpui::Task<()>) {
        self.held = false;
        self.hold = Some(hold);
    }

    /// The press lasted: its history menu opens, and the release is no click.
    pub(crate) fn hold_fired(&mut self) {
        self.hold = None;
        self.held = true;
    }

    /// The press ended before its history menu opened.
    pub(crate) fn end_hold(&mut self) {
        self.hold = None;
    }

    /// Whether the press opened its history menu (asked once: its click is swallowed).
    pub(crate) fn take_held(&mut self) -> bool {
        std::mem::take(&mut self.held)
    }
}

/// The folder as text in the address bar: "This PC" by its name (typed back, it is the virtual folder again) and
/// the trash, the jobs view, a comparison and a saved search (from `saved`) by their names when only shown (`typed`:
/// the text a click starts editing), other paths as they are.
pub(crate) fn address_text<'a>(folder: &'a PlaceText, typed: bool, saved: &[SavedSearch]) -> std::borrow::Cow<'a, str> {
    match folder.place() {
        Some(Place::ThisPc) => filemar_i18n::t("common.this_pc").into(),
        Some(Place::Trash) if !typed => filemar_i18n::t(filemar_platform::current().capabilities().trash_name).into(),
        Some(Place::Jobs) if !typed => filemar_i18n::t("jobs.title").into(),
        Some(Place::Compare(id)) if !typed => filemar_i18n::tf!("compare.tab_title", id).into(),
        Some(Place::SavedSearch(id)) if !typed => filemar_ui_base::format::saved_search_name(*id, saved).into(),
        _ => folder.path().to_string_lossy(),
    }
}

/// "Back  Alt+Left" from the command registry.
pub(crate) fn tooltip(label: &str, cmd: crate::commands::Cmd, cx: &gpui::App) -> String {
    match crate::commands::keymap::shortcut_label(cmd, cx) {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}
