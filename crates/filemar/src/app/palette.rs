//! Quick jump (Ctrl+P): open tabs, favorite, pinned and recent folders and every command in one searchable list.
//! Commands only (Ctrl+Shift+P): the ready commands with their menu path and shortcut. Arrow keys move, Enter runs,
//! Esc or a click outside closes. A typed path that exists as text ("~/x", "C:\x") can be opened directly.
//! [`PalettePart`] is the window's part: it owns the commands Command palette, Quick jump and Recent files.

use super::item_actions;
use super::palette;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::workspace;
use crate::action_error::Action;
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{COMMANDS, Cmd, Command, Menu, Submenu};
use crate::tabs::TabId;
use crate::widgets::cursor::{Move, Rows};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::navigation::FavoriteTarget;
use filemar_core::tags::TagDef;
use filemar_fs::path::Place;
use filemar_fs::search::SavedSearchId;
use filemar_fs::tags::TagId;
use filemar_i18n::tr_mark;
use filemar_i18n::{Language, t};
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::{self, metrics as m, mix};
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use std::path::PathBuf;

const WIDTH: f32 = 600.0;
const MAX_ROWS: usize = 12;

enum Entry {
    Command(&'static Command),
    Tab {
        id: TabId,
        title: String,
        path: String,
    },
    Folder {
        place: Place,
        /// Its address as the palette shows and searches it.
        address: String,
        kind: &'static str,
    },
    File {
        path: String,
    },
    Custom {
        id: CustomCommandId,
        name: String,
    },
    /// A tag of the tag list: toggles it on the selection.
    Tag {
        tag: TagId,
    },
    /// A saved search: shows its results.
    Search {
        id: SavedSearchId,
        name: String,
    },
}

#[derive(Clone)]
pub(super) enum PaletteAction {
    Run(Cmd),
    /// Show the tab with this id (when it is still open).
    Tab(TabId),
    Folder(Place),
    /// Open a recent file.
    File(PathBuf),
    /// Run this custom command.
    Custom(CustomCommandId),
    /// Toggle the tag on the selection.
    Tag(TagId),
}

/// What the palette tells the window: run something, or it closed.
pub(super) enum PaletteEvent {
    Action(PaletteAction),
    Closed,
}

/// What quick jump offers besides the commands.
#[derive(Default)]
pub(super) struct JumpSources {
    /// (tab id, title, path); the id, not the index, so tabs closing or arriving meanwhile do not matter.
    pub(crate) tabs: Vec<(TabId, String, String)>,
    /// (place, its address, "Favorite" / "Recent")
    pub(crate) folders: Vec<(Place, String, &'static str)>,
    /// Recently opened files, newest first.
    pub(crate) files: Vec<String>,
    /// Custom commands: (id, name).
    pub(crate) custom: Vec<(CustomCommandId, String)>,
    /// The tags, in tag list order.
    pub(crate) tags: Vec<TagId>,
    /// The saved searches: (id, name).
    pub(crate) searches: Vec<(SavedSearchId, String)>,
}

/// Which list the palette shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PaletteMode {
    Jump,
    Commands,
    Files,
}

pub(super) struct CommandPalette {
    pub(crate) mode: PaletteMode,
    input: Entity<TextInput>,
    selected: usize,
    /// Lowercase search text per entry, built when the palette opens.
    haystack: Vec<(String, Entry)>,
    matches: Vec<usize>,
    _input_sub: Subscription,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

impl CommandPalette {
    pub(super) fn new(mode: PaletteMode, sources: JumpSources, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = match mode {
            PaletteMode::Commands => t("palette.type_command_e_g"),
            PaletteMode::Files => t("palette.recently_opened_files_type"),
            PaletteMode::Jump => t("palette.go_tab_folder_command"),
        };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(hint);
            input.options_mut().forward_keys = true;
            input
        });
        let sub = cx.subscribe_in(&input, window, Self::input_event);
        TextInput::focus(&input, window, cx);
        let mut palette =
            CommandPalette { mode, input, selected: 0, haystack: Vec::new(), matches: Vec::new(), _input_sub: sub };
        palette.fill(sources);
        palette.refilter(cx);
        palette
    }

    fn fill(&mut self, sources: JumpSources) {
        for (id, title, path) in sources.tabs {
            let text = format!("tab {title} {path}").to_lowercase();
            self.haystack.push((text, Entry::Tab { id, title, path }));
        }
        for (place, address, kind) in sources.folders {
            let text = format!("{} {} {address}", Language::ENGLISH.text(kind), t(kind)).to_lowercase();
            self.haystack.push((text, Entry::Folder { place, address, kind }));
        }
        let kind = t("palette.recent_file");
        for path in sources.files {
            let text = format!("recent file {kind} {path}").to_lowercase();
            self.haystack.push((text, Entry::File { path }));
        }
        let kind = t("palette.custom_command");
        for (id, name) in sources.custom {
            let text = format!("tools custom command {kind} {name}").to_lowercase();
            self.haystack.push((text, Entry::Custom { id, name }));
        }
        let kind = t("common.tags");
        for tag in sources.tags {
            let text = format!("edit tags tag {kind} {tag}").to_lowercase();
            self.haystack.push((text, Entry::Tag { tag }));
        }
        let kind = t("common.saved_searches");
        for (id, name) in sources.searches {
            let text = format!("go saved searches saved search {kind} {name}").to_lowercase();
            self.haystack.push((text, Entry::Search { id, name }));
        }
        if self.mode == PaletteMode::Files {
            return;
        }
        // The tag entries above name the tags; "Tag 1" … "Tag 9" would only repeat them.
        for c in COMMANDS.iter().filter(|c| c.shown() && !matches!(c.id, Cmd::ToggleTag(_))) {
            // Other words people look for it by, in English and the UI language.
            let words = match c.id {
                Cmd::CompareFiles => tr_mark!("palette.words_compare_files"),
                _ => "",
            };
            let words = if words.is_empty() {
                String::new()
            } else {
                format!("{} {}", Language::ENGLISH.text(words), t(words))
            };
            let text = format!(
                "{} {} {} {} {} {words}",
                c.menu.label(),
                c.submenu_text().unwrap_or(""),
                c.text(),
                c.submenu.map_or("", Submenu::label),
                c.label
            )
            .to_lowercase();
            self.haystack.push((text, Entry::Command(c)));
        }
    }

    fn refilter(&mut self, cx: &Context<Self>) {
        let query = self.input.read(cx).text().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        self.matches.clear();
        self.matches.extend(
            self.haystack
                .iter()
                .enumerate()
                .filter(|(_, (text, _))| words.iter().all(|w| text.contains(w)))
                .map(|(i, _)| i),
        );
        self.selected = self.selected.min(self.matches.len().saturating_sub(1));
    }

    /// A typed address of its own, such as an absolute path, `~/…` or `sftp://…` (opened with Enter when nothing else
    /// matches); a relative path names nothing here.
    fn typed_place(&self, cx: &Context<Self>) -> Option<Place> {
        if self.mode == PaletteMode::Commands {
            return None;
        }
        crate::nav::typed::place(self.input.read(cx).text(), None).ok()
    }

    fn input_event(&mut self, _: &Entity<TextInput>, e: &InputEvent, _: &mut Window, cx: &mut Context<Self>) {
        match e {
            InputEvent::Changed => {
                self.selected = 0;
                self.refilter(cx);
            }
            InputEvent::Submit => self.run_selected(cx),
            InputEvent::Cancel => cx.emit(PaletteEvent::Closed),
            // Home and End stay the text field's.
            InputEvent::Key(key) => {
                if let Some(mv) = Move::of_key(Some(*key)) {
                    let rows = Rows::new(self.matches.len(), MAX_ROWS - 1);
                    self.selected = rows.step(Some(self.selected), mv).unwrap_or(0);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn run_selected(&mut self, cx: &mut Context<Self>) {
        let action = match self.matches.get(self.selected) {
            Some(&i) => Some(action(&self.haystack[i].1)),
            None => self.typed_place(cx).map(PaletteAction::Folder),
        };
        if let Some(action) = action {
            cx.emit(PaletteEvent::Action(action));
        }
    }

    /// Prefix (menu path, kind), label and right-aligned text of an entry.
    fn texts(entry: &Entry, cx: &gpui::App) -> (String, String, Option<String>) {
        match entry {
            Entry::Command(cmd) => {
                let path = match cmd.submenu {
                    Some(_) => format!("{} › {} › ", cmd.menu.label(), cmd.submenu_text().unwrap_or("")),
                    None => format!("{} › ", cmd.menu.label()),
                };
                (path, cmd.text().to_owned(), crate::commands::keymap::shortcut_label(cmd.id, cx))
            }
            Entry::Tab { title, path, .. } => (format!("{} › ", t("palette.tab")), title.clone(), Some(path.clone())),
            Entry::Folder { address, kind, .. } => (format!("{} › ", t(kind)), address.clone(), None),
            Entry::Custom { name, .. } => (format!("{} › ", t("palette.custom_command")), name.clone(), None),
            Entry::Tag { tag } => (format!("{} › {} › ", Menu::Edit.label(), t("common.tags")), tag.to_string(), None),
            Entry::Search { name, .. } => {
                (format!("{} › {} › ", Menu::Go.label(), t("common.saved_searches")), name.clone(), None)
            }
            Entry::File { path } => {
                let (folder, name) = match path.rfind(['/', '\\']) {
                    Some(i) => (&path[..i], &path[i + 1..]),
                    None => ("", path.as_str()),
                };
                (format!("{} › ", t("palette.recent_file")), name.to_owned(), Some(folder.to_owned()))
            }
        }
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let mut list = div().flex().flex_col().mt(px(4.0));
        if self.matches.is_empty() {
            let text = match self.typed_place(cx) {
                Some(place) => filemar_i18n::tf!("palette.enter_opens", place),
                None => t("palette.nothing_found").to_owned(),
            };
            list = list.child(div().px(px(8.0)).py(px(6.0)).text_color(p.text_secondary).child(text));
        }
        let first = self.selected.saturating_sub(MAX_ROWS - 1);
        for (row, &index) in self.matches.iter().enumerate().skip(first).take(MAX_ROWS) {
            let (prefix, label, right) = Self::texts(&self.haystack[index].1, cx);
            let selected = row == self.selected;
            list = list.child(
                div()
                    .id(row)
                    .flex()
                    .items_center()
                    .h(px(m::MENU_ITEM_HEIGHT))
                    .px(px(8.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .when(selected, |d| d.bg(mix(p.popup, p.accent, 0.25)))
                    .when(!selected, |d| d.hover(|s| s.bg(mix(p.popup, p.text, 0.06))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = row;
                        this.run_selected(cx);
                    }))
                    .child(div().flex_none().text_color(p.text_secondary).child(prefix))
                    .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(label))
                    .children(right.map(|r| div().pl(px(16.0)).flex_none().text_color(p.text_secondary).child(r))),
            );
        }
        div()
            .id("palette")
            .occlude()
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Closed)))
            .w(px(WIDTH))
            .p(px(8.0))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_lg()
            .text_color(p.text)
            .child(text_field(&self.input, p, window, cx))
            .child(list)
    }
}

fn action(entry: &Entry) -> PaletteAction {
    match entry {
        Entry::Command(c) => PaletteAction::Run(c.id),
        Entry::Tab { id, .. } => PaletteAction::Tab(*id),
        Entry::Folder { place, .. } => PaletteAction::Folder(place.clone()),
        Entry::File { path } => PaletteAction::File(PathBuf::from(path)),
        Entry::Custom { id, .. } => PaletteAction::Custom(*id),
        Entry::Tag { tag } => PaletteAction::Tag(tag.clone()),
        Entry::Search { id, .. } => PaletteAction::Folder(Place::SavedSearch(*id)),
    }
}

/// The window's part for the command palette and quick jump: the open palette, if any.
#[derive(Default)]
pub(super) struct PalettePart {
    open: Option<(Entity<CommandPalette>, Subscription)>,
}

impl PalettePart {
    /// Whether the palette is open.
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Closes the palette.
    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// The open palette, centered below the title bar.
    pub(super) fn overlay(&self, window: &Window) -> Option<impl IntoElement + use<>> {
        self.open.as_ref().map(|(palette, _)| overlay(palette, window))
    }

    /// Opens the palette in `mode`, or closes it when it already shows that mode.
    fn toggle(&mut self, mode: PaletteMode, wcx: &mut WinCx<'_, '_>) {
        if self.open.as_ref().is_some_and(|(p, _)| p.read(wcx.cx).mode == mode) {
            self.close_and_focus(wcx);
            return;
        }
        let cx = &mut *wcx.cx;
        let sources = match mode {
            PaletteMode::Commands => {
                let (custom, tags, searches) = (custom_names(cx), tag_names(cx), search_names(cx));
                JumpSources { custom, tags, searches, ..Default::default() }
            }
            PaletteMode::Files => {
                let files = SessionStore::read(cx).recent_files.iter().take(30).map(ToString::to_string).collect();
                JumpSources { files, ..Default::default() }
            }
            PaletteMode::Jump => jump_sources(wcx.read, cx),
        };
        let window = &mut *wcx.window;
        let palette = cx.new(|cx| CommandPalette::new(mode, sources, window, cx));
        let sub = cx.subscribe_in(&palette, window, |root, _, event: &PaletteEvent, window, cx| {
            let action = match event {
                PaletteEvent::Action(action) => Some(action.clone()),
                PaletteEvent::Closed => None,
            };
            root.with_part(palette::at, window, cx, |p, wcx| p.event(action, wcx));
        });
        self.open = Some((palette, sub));
        wcx.request(WindowRequest::Notify);
    }

    fn close_and_focus(&mut self, wcx: &mut WinCx<'_, '_>) {
        self.close();
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// The palette closed, with what was chosen in it (none: it was dismissed): it closes, the list gets the
    /// keyboard, then the choice runs.
    fn event(&mut self, action: Option<PaletteAction>, wcx: &mut WinCx<'_, '_>) {
        self.close_and_focus(wcx);
        let Some(action) = action else { return };
        let request = match action {
            PaletteAction::Run(cmd) => WindowRequest::Run(cmd),
            PaletteAction::Tab(id) => return wcx.later(workspace::at, move |w, wcx| w.activate_id(id, wcx)),
            // Also from a shell tab or the jobs view, which have no list.
            PaletteAction::Folder(path) => return wcx.later(workspace::at, move |w, wcx| w.go(path, wcx)),
            PaletteAction::File(path) => {
                let platform = filemar_platform::current();
                // Opening may block (file associations); never on the UI thread.
                filemar_ui_base::worker::spawn("open-file", move || {
                    let opened =
                        crate::archive::require_local(&path).and_then(|local| platform.launcher().open(&local, None));
                    if let Err(e) = opened {
                        filemar_ui_base::notice::failure(Action::Open(path).failed(e));
                    }
                });
                return;
            }
            PaletteAction::Custom(id) => {
                return wcx.later(item_actions::at, move |_, wcx| item_actions::run_custom_command(id, wcx));
            }
            PaletteAction::Tag(tag) => {
                return wcx.later(item_actions::at, move |_, wcx| super::tagging::toggle_tag(&tag, wcx));
            }
        };
        wcx.request(request);
    }
}

impl CommandTarget for PalettePart {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        let mode = match cmd {
            Cmd::CommandPalette => PaletteMode::Commands,
            Cmd::QuickJump => PaletteMode::Jump,
            Cmd::RecentFiles => PaletteMode::Files,
            _ => return,
        };
        self.toggle(mode, wcx);
    }

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &gpui::App) -> Option<bool> {
        None
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &gpui::App) -> Option<bool> {
        None
    }
}

/// What quick jump offers besides the commands: the open tabs, favorite and recent folders, recent files, custom
/// commands, tags and saved searches.
fn jump_sources(read: WinRead<'_>, cx: &gpui::App) -> JumpSources {
    let mut sources = JumpSources::default();
    let tabs = read.tabs();
    let s = SettingsStore::read(cx);
    let saved = &s.search.saved_searches;
    for tab in tabs.strip().tabs() {
        sources.tabs.push((tab.id(), tab.short_title(cx).into_owned(), tab.place().address(saved).into_owned()));
    }
    // Favorite files are jumped to through Recent files and their folder.
    let folders = s.navigation.favorites.iter().filter_map(|f| match f.target() {
        FavoriteTarget::Folder(place) => Some(place),
        FavoriteTarget::File(_) => None,
    });
    let entry = |place: &Place, kind| (place.clone(), place.address(saved).into_owned(), kind);
    sources.folders.extend(folders.map(|place| entry(place, tr_mark!("common.favorite"))));
    let current = Some(tabs.strip().active_tab().place());
    let case = filemar_platform::current().path_case();
    sources.folders.extend(
        SessionStore::read(cx)
            .recent_folders
            .menu(current, 30, case)
            .map(|place| entry(place, tr_mark!("palette.recent"))),
    );
    sources.files.extend(SessionStore::read(cx).recent_files.iter().take(30).map(ToString::to_string));
    sources.custom = custom_names(cx);
    sources.tags = tag_names(cx);
    sources.searches = search_names(cx);
    sources
}

/// Custom commands with a program: (id, name).
fn custom_names(cx: &gpui::App) -> Vec<(CustomCommandId, String)> {
    let commands = &SettingsStore::read(cx).tools.custom_commands;
    commands.iter().filter(|c| !c.program.trim().is_empty()).map(|c| (c.id, c.name.clone())).collect()
}

/// The tags, in tag list order.
fn tag_names(cx: &gpui::App) -> Vec<TagId> {
    SettingsStore::read(cx).list.tags.iter().flatten().map(TagDef::id).collect()
}

/// Names of the saved searches, in their order.
fn search_names(cx: &gpui::App) -> Vec<(SavedSearchId, String)> {
    SettingsStore::read(cx).search.saved_searches.iter().map(|s| (s.id, s.name.clone())).collect()
}

/// Shows the palette centered below the title bar.
fn overlay(palette: &Entity<CommandPalette>, window: &Window) -> impl IntoElement + use<> {
    let x = (window.viewport_size().width - px(WIDTH)) / 2.0;
    gpui::deferred(gpui::anchored().position(gpui::point(x, px(m::TITLE_BAR_HEIGHT + 16.0))).child(palette.clone()))
        .with_priority(1)
}

pub(super) use super::bars::palette_at as at;
