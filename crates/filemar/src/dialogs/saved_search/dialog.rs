//! The saved search dialog's entity: the fields, the choices, the folder lookup, the checks and Save.

use super::choices::{self, Choices, DateMode, PeriodCount};
use super::folder_check::FolderCheck;
use super::inputs::Inputs;
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::number_field::{NumberEvent, NumberField};
use crate::widgets::{InputEvent, TextInput};
use filemar_core::copy_path::PathStyle;
use filemar_fs::listing::ExtList;
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::search::{self, Modified, SavedSearch, SavedSearchId, SizeLimit, SizeUnit};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, PathPromptOptions, Window};
use std::path::{Path, PathBuf};

pub(crate) enum SavedSearchEvent {
    Cancel,
    Save(Box<SavedSearch>),
}

/// The drop-downs of the saved search dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SavedSearchMenu {
    MinUnit,
    MaxUnit,
    DateMode,
    Period,
}

impl From<SavedSearchMenu> for gpui::ElementId {
    fn from(menu: SavedSearchMenu) -> Self {
        gpui::ElementId::NamedInteger("saved-search-menu".into(), menu as u64)
    }
}

pub(crate) struct SavedSearchDialog {
    /// The search being edited (its id stays), or a new one's id.
    id: SavedSearchId,
    mode: DialogMode,
    /// The other saved searches (names are not taken twice; the suggested name avoids theirs).
    others: Vec<SavedSearch>,
    inputs: Inputs,
    choices: Choices,
    menus: DropdownSlot<SavedSearchMenu>,
    folder_check: FolderCheck,
}

impl EventEmitter<SavedSearchEvent> for SavedSearchDialog {}

impl Focusable for SavedSearchDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let inputs = &self.inputs;
        let field = if inputs.folder.read(cx).text().trim().is_empty() { &inputs.folder } else { &inputs.name };
        field.read(cx).focus_handle(cx)
    }
}

impl SavedSearchDialog {
    /// Filled with `search`; `mode` says whether it is stored already (title and Save's text follow).
    pub(crate) fn new(search: SavedSearch, mode: DialogMode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |text: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            let input = cx.new(|cx| TextInput::new(window, cx).with_placeholder(placeholder));
            input.update(cx, |i, cx| i.set_text(text, cx));
            cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
                InputEvent::Submit => this.save(cx),
                InputEvent::Cancel => cx.emit(SavedSearchEvent::Cancel),
                InputEvent::Changed => cx.notify(),
                _ => {}
            })
            .detach();
            input
        };
        let size_text = |limit: Option<SizeLimit>| limit.map(|l| l.value.to_string()).unwrap_or_default();
        let (date_mode, count, period, from, to) = choices::date_range(&search.modified);
        let count = cx.new(|cx| NumberField::new(PeriodCount::new(count), window, cx));
        cx.subscribe(&count, |this, _, e: &NumberEvent<PeriodCount>, cx| match e {
            NumberEvent::Submit => this.save(cx),
            NumberEvent::Cancel => cx.emit(SavedSearchEvent::Cancel),
            NumberEvent::Changed(_) => cx.notify(),
        })
        .detach();
        let example_folder = match filemar_platform::current().capabilities().os.path_style() {
            PathStyle::Windows => r"C:\Users\me\Documents",
            PathStyle::Unix => "/home/me",
        };
        let folder_text = search.folder.as_ref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = field(&folder_text, example_folder, window, cx);
        cx.observe(&folder, |this, _, cx| this.check_folder(cx)).detach();
        let others =
            SettingsStore::read(cx).search.saved_searches.iter().filter(|s| s.id != search.id).cloned().collect();
        let name = field(&search.name, "", window, cx);
        let name_pattern = field(&search.name_pattern, t("saved_search.name_pattern_placeholder"), window, cx);
        let extensions = field(&search.extensions.to_string(), "jpg; png; pdf", window, cx);
        let content = field(&search.content, t("saved_search.content_placeholder"), window, cx);
        let min_size = field(&size_text(search.min_size), "10", window, cx);
        let max_size = field(&size_text(search.max_size), "500", window, cx);
        let date = |date: Option<chrono::NaiveDate>| date.map(search::date_text).unwrap_or_default();
        let from = field(&date(from), "2026-01-31", window, cx);
        let to = field(&date(to), "2026-12-31", window, cx);
        let mut this = Self {
            id: search.id,
            mode,
            others,
            inputs: Inputs { name, folder, name_pattern, extensions, content, min_size, max_size, count, from, to },
            choices: Choices {
                min_unit: search.min_size.map_or(SizeUnit::Mb, |l| l.unit),
                max_unit: search.max_size.map_or(SizeUnit::Mb, |l| l.unit),
                subfolders: search.subfolders,
                hidden: search.hidden,
                kind: search.kind,
                date_mode,
                period,
            },
            menus: DropdownSlot::default(),
            folder_check: FolderCheck::new(),
        };
        this.check_folder(cx);
        this
    }

    /// Whether the search is stored already (title and Save's text follow).
    pub(super) fn mode(&self) -> DialogMode {
        self.mode
    }

    pub(super) fn inputs(&self) -> &Inputs {
        &self.inputs
    }

    pub(super) fn choices(&self) -> &Choices {
        &self.choices
    }

    pub(super) fn menus(&self) -> &DropdownSlot<SavedSearchMenu> {
        &self.menus
    }

    /// The drop-downs' slot, for the drop-down widget.
    pub(super) fn menus_mut(&mut self) -> &mut DropdownSlot<SavedSearchMenu> {
        &mut self.menus
    }

    /// Changes a check box's, radio button's or drop-down's value.
    pub(super) fn choose(&mut self, f: impl FnOnce(&mut Choices), cx: &mut Context<Self>) {
        f(&mut self.choices);
        cx.notify();
    }

    /// The name a search without a name of its own gets (the name field's placeholder).
    pub(super) fn suggested_name(&self, cx: &App) -> String {
        let folder = Path::new(self.inputs.folder.read(cx).text().trim());
        search::suggest_saved_name(&self.others, folder, self.id, t("saved_search.default_name"))
    }

    /// Looks the typed folder up on a worker (it may be on a slow drive) unless that text was looked up already.
    fn check_folder(&mut self, cx: &mut Context<Self>) {
        let text = self.inputs.folder.read(cx).text().trim().to_owned();
        if !self.folder_check.begin(&text) {
            return;
        }
        // The placeholder follows the folder while no name of its own is typed.
        let suggestion = self.suggested_name(cx);
        self.inputs.name.update(cx, |i, _| i.set_placeholder(suggestion));
        if text.is_empty() || on_server(&text) {
            return;
        }
        let path = PathBuf::from(&text);
        let work = move || std::fs::metadata(&path).is_ok_and(|m| m.is_dir());
        filemar_ui_base::worker::run(cx, "saved-search-folder", work, move |this, exists, cx| {
            let Some(exists) = exists else { return };
            if this.folder_check.found(&text, exists) {
                cx.notify();
            }
        });
    }

    /// A size field's limit: `Ok(None)` when empty, `Err` when it is not a whole number.
    fn size(input: &Entity<TextInput>, unit: SizeUnit, cx: &App) -> Result<Option<SizeLimit>, ()> {
        let text = input.read(cx).text().trim();
        if text.is_empty() {
            return Ok(None);
        }
        text.parse::<u64>().map(|value| Some(SizeLimit { value, unit })).map_err(|_| ())
    }

    /// The search as entered (the name filled in when left empty).
    pub(super) fn search(&self, cx: &App) -> SavedSearch {
        let (inputs, choices) = (&self.inputs, &self.choices);
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_owned();
        let date = |e: &Entity<TextInput>| search::parse_date(e.read(cx).text());
        let name = match text(&inputs.name) {
            n if n.is_empty() => self.suggested_name(cx),
            n => n,
        };
        let count = inputs.count.read(cx).value().get();
        let modified = match choices.date_mode {
            DateMode::Any => Modified::Any,
            DateMode::Within => Modified::Within { count, unit: choices.period },
            DateMode::OlderThan => Modified::OlderThan { count, unit: choices.period },
            DateMode::Between => Modified::Between { from: date(&inputs.from), to: date(&inputs.to) },
        };
        SavedSearch {
            id: self.id,
            name,
            folder: local_folder(inputs.folder.read(cx).text()),
            subfolders: choices.subfolders,
            hidden: choices.hidden,
            name_pattern: text(&inputs.name_pattern),
            extensions: ExtList::parse(inputs.extensions.read(cx).text()),
            content: text(&inputs.content),
            kind: choices.kind,
            min_size: Self::size(&inputs.min_size, choices.min_unit, cx).ok().flatten(),
            max_size: Self::size(&inputs.max_size, choices.max_unit, cx).ok().flatten(),
            modified,
        }
    }

    /// Why the name field's text cannot be taken (a message id), shown beside the field.
    pub(super) fn name_problem(&self, cx: &App) -> Option<&'static str> {
        let name = self.inputs.name.read(cx).text().trim();
        (!name.is_empty() && search::saved_name_taken(&self.others, name, self.id))
            .then_some(tr_mark!("saved_search.name_taken"))
    }

    /// Why the search cannot be saved yet (a message id); `None` when it can.
    pub(super) fn problem(&self, cx: &App) -> Option<&'static str> {
        let (inputs, choices) = (&self.inputs, &self.choices);
        let folder = inputs.folder.read(cx).text().trim();
        if folder.is_empty() {
            return Some(tr_mark!("saved_search.folder_needed"));
        }
        if on_server(folder) {
            return Some(tr_mark!("list.search_not_on_server"));
        }
        if self.folder_check.missing() || local_folder(folder).is_none() {
            return Some(tr_mark!("saved_search.folder_not_found"));
        }
        if let Some(problem) = self.name_problem(cx) {
            return Some(problem);
        }
        let (min, max) =
            (Self::size(&inputs.min_size, choices.min_unit, cx), Self::size(&inputs.max_size, choices.max_unit, cx));
        match (min, max) {
            (Err(()), _) | (_, Err(())) => return Some(tr_mark!("saved_search.size_invalid")),
            (Ok(Some(min)), Ok(Some(max))) if min.bytes() > max.bytes() => {
                return Some(tr_mark!("saved_search.size_range"));
            }
            _ => {}
        }
        if choices.date_mode == DateMode::Between {
            let date = |e: &Entity<TextInput>| {
                let text = e.read(cx).text().trim();
                text.is_empty() || search::parse_date(text).is_some()
            };
            let both_empty =
                inputs.from.read(cx).text().trim().is_empty() && inputs.to.read(cx).text().trim().is_empty();
            if !date(&inputs.from) || !date(&inputs.to) || both_empty {
                return Some(tr_mark!("saved_search.date_invalid"));
            }
        }
        None
    }

    /// Saves unless something is missing; also before the folder is looked up (a folder that is gone by the time
    /// the search runs only finds nothing).
    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if self.problem(cx).is_none() {
            cx.emit(SavedSearchEvent::Save(Box::new(self.search(cx))));
        }
    }

    pub(super) fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = Some(t("ops.choose_folder").into());
        let chosen =
            cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt });
        let input = self.inputs.folder.clone();
        cx.spawn_in(window, async move |_, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(folder) = paths.into_iter().next() else { return };
            input.update(cx, |input, cx| input.set_text(folder.to_string_lossy().into_owned(), cx));
        })
        .detach();
    }
}

/// Whether the typed folder is a server's (a saved search runs only on this computer).
fn on_server(text: &str) -> bool {
    crate::nav::typed::place(text, None).is_ok_and(|place| place.is_remote())
}

/// The folder on this computer the typed text names; `None` for any other place and for no text.
fn local_folder(text: &str) -> Option<LocalPath> {
    crate::nav::typed::place(text.trim(), None).ok().and_then(Place::into_local_folder)
}
