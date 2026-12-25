//! The saved search dialog's entity: the fields, the choices, the folder lookup, the checks and Save.

use super::choices::{Choices, DateInput, DateMode, PeriodCount, SavedSearchProblem};
use super::folder_check::FolderCheck;
use super::inputs::Inputs;
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::widgets::dialog_size::{DialogSize, Resize};
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::modal;
use crate::widgets::number_field::{NumberEvent, NumberField};
use crate::widgets::{InputEvent, TextInput};
use filemar_fs::listing::{ExtList, NamePatterns};
use filemar_fs::search::{self, ContentQuery, Modified, SavedSearch, SavedSearchId, SearchRoot, SizeLimit, SizeUnit};
use filemar_i18n::t;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, PathPromptOptions, Window};
use std::path::{Path, PathBuf};

/// How the dialog closed; both ways tell the size it had, which the window keeps for the next time.
pub(crate) enum SavedSearchEvent {
    Cancel { size: DialogSize },
    Save { search: Box<SavedSearch>, size: DialogSize },
}

/// The dialog's size when first opened: a form whose height follows its fields, so only its width can be dragged.
pub(crate) fn initial_size() -> DialogSize {
    DialogSize::width(m::SAVED_SEARCH_WIDTH, m::SAVED_SEARCH_MIN_WIDTH)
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
    size: DialogSize,
    /// A drag at the grip, while it runs.
    resize: Option<Resize>,
}

impl EventEmitter<SavedSearchEvent> for SavedSearchDialog {}

impl Focusable for SavedSearchDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.inputs.name.read(cx).focus_handle(cx)
    }
}

impl SavedSearchDialog {
    /// Filled with `search`; `mode` says whether it is stored already (title and Save's text follow); `size` as the
    /// window kept it.
    pub(crate) fn new(
        search: SavedSearch,
        mode: DialogMode,
        size: DialogSize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |text: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            let input = cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(placeholder));
            input.update(cx, |i, cx| i.set_text(text, cx));
            cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
                InputEvent::Submit => this.save(cx),
                InputEvent::Cancel => this.cancel(cx),
                InputEvent::Changed => cx.notify(),
                _ => {}
            })
            .detach();
            input
        };
        let size_text = |limit: Option<SizeLimit>| limit.map(|l| l.value.to_string()).unwrap_or_default();
        let DateInput { mode: date_mode, count, period, from, to } = DateInput::of(&search.modified);
        let count = cx.new(|cx| NumberField::new(PeriodCount::new(count), modal::layer(), window, cx));
        cx.subscribe(&count, |this, _, e: &NumberEvent<PeriodCount>, cx| match e {
            NumberEvent::Submit => this.save(cx),
            NumberEvent::Cancel => this.cancel(cx),
            NumberEvent::Changed(_) => cx.notify(),
        })
        .detach();
        let folder_text = search.folder.folder().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = field(&folder_text, t("saved_search.shown_folder_hint"), window, cx);
        cx.observe(&folder, |this, _, cx| this.check_folder(cx)).detach();
        let others =
            SettingsStore::read(cx).search.saved_searches.iter().filter(|s| s.id != search.id).cloned().collect();
        let name = field(&search.name, "", window, cx);
        let name_patterns = search.name_patterns.as_ref().map_or("", NamePatterns::text);
        let name_pattern = field(name_patterns, t("saved_search.name_pattern_placeholder"), window, cx);
        let extensions = field(&search.extensions.to_string(), "jpg; png; pdf", window, cx);
        let content = search.content.as_ref().map_or("", ContentQuery::text);
        let content = field(content, t("saved_search.content_placeholder"), window, cx);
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
            size,
            resize: None,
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

    /// A size field's limit; `None` when the field is empty.
    fn size(input: &Entity<TextInput>, unit: SizeUnit, cx: &App) -> Result<Option<SizeLimit>, SavedSearchProblem> {
        let text = input.read(cx).text().trim();
        if text.is_empty() {
            return Ok(None);
        }
        let value = text.parse::<u64>().map_err(|_| SavedSearchProblem::SizeInvalid)?;
        Ok(Some(SizeLimit { value, unit }))
    }

    /// Where the search searches: the folder on this computer the folder field names, or (field empty) the folder
    /// shown where it is opened.
    fn folder(&self, cx: &App) -> Result<SearchRoot, SavedSearchProblem> {
        let text = self.inputs.folder.read(cx).text().trim();
        if text.is_empty() {
            return Ok(SearchRoot::Shown);
        }
        let place = crate::nav::typed::place(text, None).map_err(|_| SavedSearchProblem::FolderNotFound)?;
        if place.is_remote() {
            return Err(SavedSearchProblem::FolderOnServer);
        }
        let folder = place.into_local_folder().filter(|_| !self.folder_check.missing());
        folder.map(SearchRoot::Folder).ok_or(SavedSearchProblem::FolderNotFound)
    }

    /// The date range as chosen and typed.
    fn modified(&self, cx: &App) -> Result<Modified, SavedSearchProblem> {
        let (inputs, choices) = (&self.inputs, &self.choices);
        let count = inputs.count.read(cx).value().get();
        // A date field: `None` when it is empty.
        let date = |e: &Entity<TextInput>| match e.read(cx).text().trim() {
            "" => Ok(None),
            text => search::parse_date(text).map(Some).ok_or(SavedSearchProblem::DateInvalid),
        };
        Ok(match choices.date_mode {
            DateMode::Any => Modified::Any,
            DateMode::Within => Modified::Within { count, unit: choices.period },
            DateMode::OlderThan => Modified::OlderThan { count, unit: choices.period },
            DateMode::Between => match (date(&inputs.from)?, date(&inputs.to)?) {
                (None, None) => return Err(SavedSearchProblem::DateInvalid),
                (from, to) => Modified::Between { from, to },
            },
        })
    }

    /// The search as entered (the name filled in when left empty), or why it cannot be saved yet.
    pub(super) fn entered(&self, cx: &App) -> Result<SavedSearch, SavedSearchProblem> {
        let (inputs, choices) = (&self.inputs, &self.choices);
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_owned();
        let folder = self.folder(cx)?;
        if let Some(problem) = self.name_problem(cx) {
            return Err(problem);
        }
        let name = match text(&inputs.name) {
            n if n.is_empty() => self.suggested_name(cx),
            n => n,
        };
        let min_size = Self::size(&inputs.min_size, choices.min_unit, cx);
        let max_size = Self::size(&inputs.max_size, choices.max_unit, cx);
        let (min_size, max_size) = (min_size?, max_size?);
        if let (Some(min), Some(max)) = (min_size, max_size)
            && min.bytes() > max.bytes()
        {
            return Err(SavedSearchProblem::SizeRange);
        }
        Ok(SavedSearch {
            id: self.id,
            name,
            folder,
            subfolders: choices.subfolders,
            hidden: choices.hidden,
            name_patterns: NamePatterns::new(inputs.name_pattern.read(cx).text()),
            extensions: ExtList::parse(inputs.extensions.read(cx).text()),
            content: ContentQuery::new(inputs.content.read(cx).text()),
            kind: choices.kind,
            min_size,
            max_size,
            modified: self.modified(cx)?,
        })
    }

    /// Why the name field's text cannot be taken, shown beside the field.
    pub(super) fn name_problem(&self, cx: &App) -> Option<SavedSearchProblem> {
        let name = self.inputs.name.read(cx).text().trim();
        (!name.is_empty() && search::saved_name_taken(&self.others, name, self.id))
            .then_some(SavedSearchProblem::NameTaken)
    }

    /// Saves unless something is missing; also before the folder is looked up (a folder that is gone by the time
    /// the search runs only finds nothing).
    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if let Ok(search) = self.entered(cx) {
            cx.emit(SavedSearchEvent::Save { search: Box::new(search), size: self.size });
        }
    }

    /// Closes without saving.
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(SavedSearchEvent::Cancel { size: self.size });
    }

    /// The event Esc or the X close the dialog with.
    pub(crate) fn cancelled(&self) -> SavedSearchEvent {
        SavedSearchEvent::Cancel { size: self.size }
    }

    pub(super) fn dialog_size(&self) -> DialogSize {
        self.size
    }

    pub(super) fn toggle_maximized(&mut self, cx: &mut Context<Self>) {
        self.size.toggle_maximized();
        cx.notify();
    }

    /// A drag at the grip starts at `from`.
    pub(super) fn start_resize(
        &mut self,
        from: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        self.resize = Some(self.size.start_resize(from, window.viewport_size(), p));
    }

    pub(super) fn resizing(&self) -> bool {
        self.resize.is_some()
    }

    /// The pointer of a drag at the grip moved to `at`.
    pub(super) fn resize_to(&mut self, at: gpui::Point<gpui::Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(resize) = self.resize {
            self.size.resize_to(resize, at);
            cx.notify();
        }
    }

    pub(super) fn end_resize(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.resize = None;
        cx.notify();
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
