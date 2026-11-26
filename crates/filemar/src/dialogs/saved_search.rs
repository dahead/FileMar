//! "New saved search" and "Edit saved search": the folder (the one field that is needed), an optional name (empty:
//! the folder's name, with `-1`, `-2` … behind it when taken, shown as the field's placeholder) and the criteria –
//! name, file types, content, kind, size and date modified. The input is checked while typing (the folder is looked
//! up on a worker); Save stays disabled with the reason beside it until everything fits. The look is in
//! `saved_search_view.rs`.

use super::spawn_worker;
use crate::shared::Shared;
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::number_field::{NumberEvent, NumberField};
use crate::widgets::{InputEvent, TextInput};
use filemar_core::i18n::t;
use filemar_core::listing::filter::Kind;
use filemar_core::saved_search::{self, Modified, Period, SavedSearch, SizeLimit, SizeUnit};
use filemar_core::tr_mark;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, PathPromptOptions, Window};
use std::path::PathBuf;

/// Largest count of a relative date range.
const MAX_COUNT: i64 = 9999;

pub enum SavedSearchEvent {
    Cancel,
    Save(Box<SavedSearch>),
}

/// Which kind of date range the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DateMode {
    Any,
    Within,
    OlderThan,
    Between,
}

/// What the worker found at the typed folder.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FolderState {
    Checking,
    Exists,
    Missing,
}

pub struct SavedSearchDialog {
    /// The search being edited (its id stays), or a new one's id.
    pub(super) id: String,
    pub(super) editing: bool,
    /// The other saved searches (names are not taken twice; the suggested name avoids theirs).
    pub(super) others: Vec<SavedSearch>,
    pub(super) name: Entity<TextInput>,
    pub(super) folder: Entity<TextInput>,
    pub(super) name_pattern: Entity<TextInput>,
    pub(super) extensions: Entity<TextInput>,
    pub(super) content: Entity<TextInput>,
    pub(super) min_size: Entity<TextInput>,
    pub(super) max_size: Entity<TextInput>,
    pub(super) min_unit: SizeUnit,
    pub(super) max_unit: SizeUnit,
    pub(super) subfolders: bool,
    pub(super) hidden: bool,
    pub(super) kind: Kind,
    pub(super) date_mode: DateMode,
    pub(super) count: Entity<NumberField>,
    pub(super) period: Period,
    pub(super) from: Entity<TextInput>,
    pub(super) to: Entity<TextInput>,
    pub(super) menus: DropdownSlot,
    /// The folder text last looked up and what was found there.
    pub(super) checked: (String, FolderState),
}

impl EventEmitter<SavedSearchEvent> for SavedSearchDialog {}

impl Focusable for SavedSearchDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let field = if self.folder.read(cx).text().trim().is_empty() { &self.folder } else { &self.name };
        field.read(cx).focus_handle(cx)
    }
}

impl SavedSearchDialog {
    /// Filled with `search`; `editing` says whether it is stored already (title and Save's text follow).
    pub fn new(search: SavedSearch, editing: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
        let (date_mode, count, period, from, to) = match &search.modified {
            Modified::Any => (DateMode::Any, 7, Period::Days, "", ""),
            Modified::Within { count, unit } => (DateMode::Within, *count, *unit, "", ""),
            Modified::OlderThan { count, unit } => (DateMode::OlderThan, *count, *unit, "", ""),
            Modified::Between { from, to } => (DateMode::Between, 7, Period::Days, from.as_str(), to.as_str()),
        };
        let count = cx.new(|cx| NumberField::new(i64::from(count.max(1)), 1, MAX_COUNT, window, cx));
        cx.subscribe(&count, |this, _, e: &NumberEvent, cx| match e {
            NumberEvent::Submit => this.save(cx),
            NumberEvent::Cancel => cx.emit(SavedSearchEvent::Cancel),
            NumberEvent::Changed(_) => cx.notify(),
        })
        .detach();
        let example_folder =
            if Shared::get(cx).platform.capabilities().drive_letters { r"C:\Users\me\Documents" } else { "/home/me" };
        let folder = field(&search.folder, example_folder, window, cx);
        cx.observe(&folder, |this, _, cx| this.check_folder(cx)).detach();
        let others = Shared::get(cx).settings.saved_searches.iter().filter(|s| s.id != search.id).cloned().collect();
        let mut this = Self {
            id: if search.id.is_empty() { filemar_core::ids::new_id() } else { search.id.clone() },
            editing,
            others,
            name: field(&search.name, "", window, cx),
            folder,
            name_pattern: field(&search.name_pattern, t("saved_search.name_pattern_placeholder"), window, cx),
            extensions: field(&search.extensions, "jpg; png; pdf", window, cx),
            content: field(&search.content, t("saved_search.content_placeholder"), window, cx),
            min_size: field(&size_text(search.min_size), "10", window, cx),
            max_size: field(&size_text(search.max_size), "500", window, cx),
            min_unit: search.min_size.map_or(SizeUnit::Mb, |l| l.unit),
            max_unit: search.max_size.map_or(SizeUnit::Mb, |l| l.unit),
            subfolders: search.subfolders,
            hidden: search.hidden,
            kind: search.kind,
            date_mode,
            count,
            period,
            from: field(from, "2026-01-31", window, cx),
            to: field(to, "2026-12-31", window, cx),
            menus: DropdownSlot::default(),
            checked: (String::new(), FolderState::Checking),
        };
        this.check_folder(cx);
        this
    }

    /// The name a search without a name of its own gets (the name field's placeholder).
    pub(super) fn suggested_name(&self, cx: &App) -> String {
        let folder = self.folder.read(cx).text();
        saved_search::suggest_name(&self.others, folder, &self.id, t("saved_search.default_name"))
    }

    /// Looks the typed folder up on a worker (it may be on a slow drive) unless that text was looked up already.
    fn check_folder(&mut self, cx: &mut Context<Self>) {
        let text = self.folder.read(cx).text().trim().to_owned();
        if text == self.checked.0 {
            return;
        }
        self.checked = (text.clone(), FolderState::Checking);
        // The placeholder follows the folder while no name of its own is typed.
        let suggestion = self.suggested_name(cx);
        self.name.update(cx, |i, _| i.set_placeholder(suggestion));
        if text.is_empty() || filemar_core::remote::is_remote(std::path::Path::new(&text)) {
            return;
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        let path = PathBuf::from(&text);
        spawn_worker("saved-search-folder", move || {
            let _ = tx.send(std::fs::metadata(&path).is_ok_and(|m| m.is_dir()));
        });
        cx.spawn(async move |this, cx| {
            let Ok(exists) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.checked.0 == text {
                    this.checked.1 = if exists { FolderState::Exists } else { FolderState::Missing };
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A size field's limit: `Ok(None)` when empty, `Err` when it is not a whole number.
    fn size(&self, input: &Entity<TextInput>, unit: SizeUnit, cx: &App) -> Result<Option<SizeLimit>, ()> {
        let text = input.read(cx).text().trim();
        if text.is_empty() {
            return Ok(None);
        }
        text.parse::<u64>().map(|value| Some(SizeLimit { value, unit })).map_err(|_| ())
    }

    /// The search as entered (the name filled in when left empty).
    pub(super) fn search(&self, cx: &App) -> SavedSearch {
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_owned();
        let name = match text(&self.name) {
            n if n.is_empty() => self.suggested_name(cx),
            n => n,
        };
        let count = self.count.read(cx).value() as u32;
        let modified = match self.date_mode {
            DateMode::Any => Modified::Any,
            DateMode::Within => Modified::Within { count, unit: self.period },
            DateMode::OlderThan => Modified::OlderThan { count, unit: self.period },
            DateMode::Between => Modified::Between { from: text(&self.from), to: text(&self.to) },
        };
        SavedSearch {
            id: self.id.clone(),
            name,
            folder: text(&self.folder),
            subfolders: self.subfolders,
            hidden: self.hidden,
            name_pattern: text(&self.name_pattern),
            extensions: text(&self.extensions),
            content: text(&self.content),
            kind: self.kind,
            min_size: self.size(&self.min_size, self.min_unit, cx).ok().flatten(),
            max_size: self.size(&self.max_size, self.max_unit, cx).ok().flatten(),
            modified,
        }
    }

    /// Why the name field's text cannot be taken (a message id), shown beside the field.
    pub(super) fn name_problem(&self, cx: &App) -> Option<&'static str> {
        let name = self.name.read(cx).text().trim();
        (!name.is_empty() && saved_search::name_taken(&self.others, name, &self.id))
            .then_some(tr_mark!("saved_search.name_taken"))
    }

    /// Why the search cannot be saved yet (a message id); `None` when it can.
    pub(super) fn problem(&self, cx: &App) -> Option<&'static str> {
        let folder = self.folder.read(cx).text().trim();
        if folder.is_empty() {
            return Some(tr_mark!("saved_search.folder_needed"));
        }
        if filemar_core::remote::is_remote(std::path::Path::new(folder)) {
            return Some(tr_mark!("list.search_not_on_server"));
        }
        if self.checked.1 == FolderState::Missing {
            return Some(tr_mark!("saved_search.folder_not_found"));
        }
        if let Some(problem) = self.name_problem(cx) {
            return Some(problem);
        }
        let (min, max) = (self.size(&self.min_size, self.min_unit, cx), self.size(&self.max_size, self.max_unit, cx));
        match (min, max) {
            (Err(()), _) | (_, Err(())) => return Some(tr_mark!("saved_search.size_invalid")),
            (Ok(Some(min)), Ok(Some(max))) if min.bytes() > max.bytes() => {
                return Some(tr_mark!("saved_search.size_range"));
            }
            _ => {}
        }
        if self.date_mode == DateMode::Between {
            let date = |e: &Entity<TextInput>| {
                let text = e.read(cx).text().trim();
                text.is_empty() || saved_search::parse_date(text).is_some()
            };
            let both_empty = self.from.read(cx).text().trim().is_empty() && self.to.read(cx).text().trim().is_empty();
            if !date(&self.from) || !date(&self.to) || both_empty {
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
        let input = self.folder.clone();
        cx.spawn_in(window, async move |_, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(folder) = paths.into_iter().next() else { return };
            input.update(cx, |input, cx| input.set_text(folder.to_string_lossy().into_owned(), cx));
        })
        .detach();
    }
}
