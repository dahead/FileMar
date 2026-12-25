//! Quick jump (Ctrl+P): open tabs, favorite, pinned and recent folders and every command in one searchable list.
//! Commands only (Ctrl+Shift+P): the ready commands with their menu path and shortcut. Arrow keys move, Enter runs,
//! Esc or a click outside closes. A typed path that exists as text ("~/x", "C:\x") can be opened directly. Each
//! detected shell has an entry that opens it in a new shell tab.
//! [`PalettePart`] is the window's part: it owns the commands Command palette, Quick jump and Recent files.

use super::item_actions;
use super::palette;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::terminal_actions::ShellTarget;
use super::workspace;
use crate::action_error::Action;
use crate::app_state::discovery::Discovery;
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{COMMANDS, Cmd, Command, Menu, Submenu};
use crate::tabs::TabId;
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::launch::ShellId;
use filemar_core::navigation::FavoriteTarget;
use filemar_core::tags::TagDef;
use filemar_fs::path::{ItemPath, Place, SearchView};
use filemar_fs::search::SavedSearchId;
use filemar_fs::tags::TagId;
use filemar_i18n::tr_mark;
use filemar_i18n::{Language, t};
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{self, metrics as m, mix};
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_popup::Layer;
use gpui_popup_menu::Rows;

const WIDTH: f32 = 600.0;
const MAX_ROWS: usize = 12;

/// Something the palette offers.
pub(super) enum Entry {
    Command(&'static Command),
    /// An open tab, by its id (not its index, so tabs closing or arriving meanwhile do not matter).
    Tab {
        id: TabId,
        title: String,
        /// The address of the tab's place.
        address: String,
    },
    Folder {
        place: Place,
        /// Its address as the palette shows and searches it.
        address: String,
        source: FolderSource,
    },
    /// A recently opened file.
    File(ItemPath),
    Custom {
        id: CustomCommandId,
        name: String,
    },
    /// A tag of the tag list: toggles it on the selection.
    Tag(TagId),
    /// A saved search: shows its results.
    Search {
        id: SavedSearchId,
        name: String,
    },
    /// A detected shell: opens it in a new shell tab.
    Shell {
        id: ShellId,
        name: String,
    },
}

/// Why quick jump offers a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FolderSource {
    Favorite,
    Recent,
}

impl FolderSource {
    /// The message id of the source's name.
    fn label(self) -> &'static str {
        match self {
            FolderSource::Favorite => tr_mark!("common.favorite"),
            FolderSource::Recent => tr_mark!("palette.recent"),
        }
    }
}

impl Entry {
    /// The lowercase text the typed words are looked for in.
    fn search_text(&self) -> String {
        let text = match self {
            Entry::Tab { title, address, .. } => format!("tab {title} {address}"),
            Entry::Folder { address, source, .. } => {
                let source = source.label();
                format!("{} {} {address}", Language::ENGLISH.text(source), t(source))
            }
            Entry::File(file) => format!("recent file {} {file}", t("palette.recent_file")),
            Entry::Custom { name, .. } => format!("tools custom command {} {name}", t("palette.custom_command")),
            Entry::Tag(tag) => format!("edit tags tag {} {tag}", t("common.tags")),
            Entry::Search { name, .. } => {
                format!("go saved searches saved search {} {name}", t("common.saved_searches"))
            }
            Entry::Shell { name, .. } => {
                let command = Command::get(Cmd::NewShellTab);
                format!("shell new shell tab {} {} {name}", Menu::Shell.label(), command.text())
            }
            Entry::Command(c) => {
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
                format!(
                    "{} {} {} {} {} {words}",
                    c.menu.label(),
                    c.submenu_text().unwrap_or(""),
                    c.text(),
                    c.submenu.map_or("", Submenu::label),
                    c.label
                )
            }
        };
        text.to_lowercase()
    }
}

#[derive(Clone)]
pub(super) enum PaletteAction {
    Run(Cmd),
    /// Show the tab with this id (when it is still open).
    Tab(TabId),
    Folder(Place),
    /// Open a recent file.
    File(ItemPath),
    /// Run this custom command.
    Custom(CustomCommandId),
    /// Toggle the tag on the selection.
    Tag(TagId),
    /// Open this shell in a new shell tab.
    Shell(ShellId),
}

/// What the palette tells the window: run something, or it closed.
pub(super) enum PaletteEvent {
    Action(PaletteAction),
    Closed,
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
    /// The entries, each with its lowercase search text, built when the palette opens.
    haystack: Vec<(String, Entry)>,
    matches: Vec<usize>,
    _input_sub: Subscription,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

impl CommandPalette {
    /// A palette in `mode` offering `offered` and, except for the recent files, the commands.
    pub(super) fn new(mode: PaletteMode, offered: Vec<Entry>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = match mode {
            PaletteMode::Commands => t("palette.type_command_e_g"),
            PaletteMode::Files => t("palette.recently_opened_files_type"),
            PaletteMode::Jump => t("palette.go_tab_folder_command"),
        };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).on_layer(layer()).with_placeholder(hint);
            input.options_mut().forward_keys = true;
            input
        });
        let sub = cx.subscribe_in(&input, window, Self::input_event);
        TextInput::focus(&input, window, cx);
        let mut palette =
            CommandPalette { mode, input, selected: 0, haystack: Vec::new(), matches: Vec::new(), _input_sub: sub };
        palette.fill(offered);
        palette.refilter(cx);
        palette
    }

    fn fill(&mut self, offered: Vec<Entry>) {
        let commands: &[Command] = if self.mode == PaletteMode::Files { &[] } else { &COMMANDS };
        // The tag entries name the tags; "Tag 1" … "Tag 9" would only repeat them.
        let commands = commands.iter().filter(|c| c.shown() && !matches!(c.id, Cmd::ToggleTag(_)));
        for entry in offered.into_iter().chain(commands.map(Entry::Command)) {
            self.haystack.push((entry.search_text(), entry));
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
                if let Some(mv) = key.cursor_move() {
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
            Entry::Tab { title, address, .. } => {
                (format!("{} › ", t("palette.tab")), title.clone(), Some(address.clone()))
            }
            Entry::Folder { address, source, .. } => (format!("{} › ", t(source.label())), address.clone(), None),
            Entry::Custom { name, .. } => (format!("{} › ", t("palette.custom_command")), name.clone(), None),
            Entry::Tag(tag) => (format!("{} › {} › ", Menu::Edit.label(), t("common.tags")), tag.to_string(), None),
            Entry::Search { name, .. } => {
                (format!("{} › {} › ", Menu::Go.label(), t("common.saved_searches")), name.clone(), None)
            }
            Entry::Shell { name, .. } => {
                let command = Command::get(Cmd::NewShellTab);
                (format!("{} › {} › ", Menu::Shell.label(), command.text()), name.clone(), None)
            }
            Entry::File(file) => {
                let name = file.file_name().map_or_else(|| file.to_string(), |n| n.to_string_lossy().into_owned());
                let folder = file.parent().map(|folder| folder.to_string());
                (format!("{} › ", t("palette.recent_file")), name, folder)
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
                    .rounded(px(p.control_radius()))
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
            .rounded(px(p.overlay_radius()))
            .border_1()
            .dress(&p.surface(Part::Popup, State::Rest))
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
        Entry::File(file) => PaletteAction::File(file.clone()),
        Entry::Custom { id, .. } => PaletteAction::Custom(*id),
        Entry::Tag(tag) => PaletteAction::Tag(tag.clone()),
        Entry::Search { id, .. } => PaletteAction::Folder(Place::SavedSearch(SearchView::of(*id))),
        Entry::Shell { id, .. } => PaletteAction::Shell(id.clone()),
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
    pub(super) fn overlay(&self, window: &Window, cx: &gpui::App) -> Option<impl IntoElement + use<>> {
        self.open.as_ref().map(|(palette, _)| overlay(palette, window, cx))
    }

    /// Opens the palette in `mode`, or closes it when it already shows that mode.
    fn toggle(&mut self, mode: PaletteMode, wcx: &mut WinCx<'_, '_>) {
        if self.open.as_ref().is_some_and(|(p, _)| p.read(wcx.cx).mode == mode) {
            self.close_and_focus(wcx);
            return;
        }
        let cx = &mut *wcx.cx;
        let offered = match mode {
            PaletteMode::Commands => named_entries(cx),
            PaletteMode::Files => recent_files(cx),
            PaletteMode::Jump => jump_entries(wcx.read, cx),
        };
        let window = &mut *wcx.window;
        let palette = cx.new(|cx| CommandPalette::new(mode, offered, window, cx));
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
            PaletteAction::File(file) => {
                let path = file.to_path_buf();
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
            PaletteAction::Shell(id) => {
                return wcx.later(workspace::at, move |w, wcx| w.shells().open_shell(Some(&id), ShellTarget::Tab, wcx));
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
fn jump_entries(read: WinRead<'_>, cx: &gpui::App) -> Vec<Entry> {
    let tabs = read.tabs();
    let s = SettingsStore::read(cx);
    let saved = &s.search.saved_searches;
    let mut entries: Vec<Entry> = Vec::new();
    for tab in tabs.strip().tabs() {
        let (title, address) = (tab.short_title(cx).into_owned(), tab.place().address(saved).into_owned());
        entries.push(Entry::Tab { id: tab.id(), title, address });
    }
    let folder = |place: &Place, source| Entry::Folder {
        place: place.clone(),
        address: place.address(saved).into_owned(),
        source,
    };
    // Favorite files are jumped to through Recent files and their folder.
    let favorites = s.navigation.favorites.iter().filter_map(|f| match f.target() {
        FavoriteTarget::Folder(place) => Some(place),
        FavoriteTarget::File(_) => None,
    });
    entries.extend(favorites.map(|place| folder(place, FolderSource::Favorite)));
    let current = Some(tabs.strip().active_tab().place());
    let case = filemar_platform::current().path_case();
    let recent = SessionStore::read(cx).recent_folders.menu(current, 30, case);
    entries.extend(recent.map(|place| folder(place, FolderSource::Recent)));
    entries.extend(recent_files(cx));
    entries.extend(named_entries(cx));
    entries
}

/// The files opened last, newest first.
fn recent_files(cx: &gpui::App) -> Vec<Entry> {
    SessionStore::read(cx).recent_files.iter().take(30).cloned().map(Entry::File).collect()
}

/// What has a name of its own: the custom commands with a program, the tags in tag list order, the saved searches
/// in theirs and the detected shells (none while they are not known yet).
fn named_entries(cx: &gpui::App) -> Vec<Entry> {
    let s = SettingsStore::read(cx);
    let custom = filemar_core::custom_commands::ready(&s.tools.custom_commands)
        .map(|c| Entry::Custom { id: c.id, name: c.name.clone() });
    let tags = s.list.tags.iter().flatten().map(|tag| Entry::Tag(TagDef::id(tag)));
    let searches = s.search.saved_searches.iter().map(|s| Entry::Search { id: s.id, name: s.name.clone() });
    let shells = Discovery::get(cx).shell_list(&s.terminal.custom_shells).unwrap_or_default();
    let shells = shells.into_iter().map(|shell| Entry::Shell { id: shell.id, name: shell.name.to_string() });
    custom.chain(tags).chain(searches).chain(shells).collect()
}

/// Where the palette lies: over the window, as a popup of it.
fn layer() -> Layer {
    Layer::WINDOW.popup()
}

/// Shows the palette centered below the title bar.
fn overlay(palette: &Entity<CommandPalette>, window: &Window, cx: &gpui::App) -> impl IntoElement + use<> {
    let x = (window.viewport_size().width - px(WIDTH)) / 2.0;
    layer().deferred(
        gpui::anchored()
            .position(gpui::point(x, px(super::title_bar::height_in(window, cx) + 16.0)))
            .child(palette.clone()),
    )
}

pub(super) use super::bars::palette_at as at;
