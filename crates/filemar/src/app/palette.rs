//! Quick jump (Ctrl+P): open tabs, favorite, pinned and recent folders and every command in one searchable list.
//! Commands only (Ctrl+Shift+P): the ready commands with their menu path and shortcut. Arrow keys move, Enter runs,
//! Esc or a click outside closes. A typed path that exists as text ("~/x", "C:\x") can be opened directly.

use crate::commands::{COMMANDS, Cmd, Command};
use crate::plugins::surfaces::Key;
use crate::shared::Shared;
use crate::theme::{self, metrics as m, mix};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::i18n::t;
use filemar_core::tr_mark;
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use std::path::PathBuf;

const WIDTH: f32 = 600.0;
const MAX_ROWS: usize = 12;

enum Entry {
    /// A command with its title here (a plugin's for a command it takes over in its level).
    Command(&'static Command, String),
    Tab {
        index: usize,
        title: String,
        path: String,
    },
    Folder {
        path: String,
        kind: &'static str,
    },
    File {
        path: String,
    },
    Custom {
        index: usize,
        name: String,
    },
    Plugin(PluginEntry),
    /// A plugin's view (API 0.9) and its title.
    View(Key, String),
}

/// A plugin command in the palette.
pub struct PluginEntry {
    /// `plugin.<id>.<command>`.
    pub key: String,
    pub title: String,
    pub plugin: String,
    pub shortcut: Option<String>,
}

pub enum PaletteAction {
    Run(Cmd),
    Tab(usize),
    Folder(PathBuf),
    /// Open a recent file.
    File(PathBuf),
    /// Run custom command `usize`.
    Custom(usize),
    /// Run a plugin command (`plugin.<id>.<command>`).
    Plugin(String),
    /// Show a plugin's view in the active tab.
    View(Key),
}

/// What the palette tells the window: run something, or it closed.
pub enum PaletteEvent {
    Action(PaletteAction),
    Closed,
}

/// What quick jump offers besides the commands.
#[derive(Default)]
pub struct JumpSources {
    /// (tab index, title, path)
    pub tabs: Vec<(usize, String, String)>,
    /// (path, "Favorite" / "Pinned" / "Recent")
    pub folders: Vec<(String, &'static str)>,
    /// Recently opened files, newest first.
    pub files: Vec<String>,
    /// Custom commands: (index, name).
    pub custom: Vec<(usize, String)>,
    pub plugins: Vec<PluginEntry>,
    /// The plugins' views that go with the active list: (surface, title).
    pub views: Vec<(Key, String)>,
    /// The commands shown here with their titles (in a plugin's level only those it offers).
    pub commands: Vec<(&'static Command, String)>,
    /// The second list is shown: its commands take their keys (F5, F6).
    pub second: bool,
}

/// Which list the palette shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PaletteMode {
    Jump,
    Commands,
    Files,
}

pub struct CommandPalette {
    pub mode: PaletteMode,
    input: Entity<TextInput>,
    selected: usize,
    /// Lowercase search text per entry, built when the palette opens.
    haystack: Vec<(String, Entry)>,
    matches: Vec<usize>,
    /// The second list is shown (which shortcut a command shows).
    second: bool,
    _input_sub: Subscription,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

impl CommandPalette {
    pub fn new(mode: PaletteMode, sources: JumpSources, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = match mode {
            PaletteMode::Commands => t("Type a command, e.g. theme dark"),
            PaletteMode::Files => t("Recently opened files – type to filter"),
            PaletteMode::Jump => t("Go to a tab, folder or command – or type a path"),
        };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(hint);
            input.forward_keys = true;
            input
        });
        let sub = cx.subscribe_in(&input, window, Self::input_event);
        TextInput::focus(&input, window, cx);
        let mut palette = CommandPalette {
            mode,
            input,
            selected: 0,
            haystack: Vec::new(),
            matches: Vec::new(),
            second: sources.second,
            _input_sub: sub,
        };
        palette.fill(sources);
        palette.refilter(cx);
        palette
    }

    fn fill(&mut self, sources: JumpSources) {
        for (index, title, path) in sources.tabs {
            let text = format!("tab {title} {path}").to_lowercase();
            self.haystack.push((text, Entry::Tab { index, title, path }));
        }
        for (path, kind) in sources.folders {
            let text = format!("{} {} {path}", kind, t(kind)).to_lowercase();
            self.haystack.push((text, Entry::Folder { path, kind }));
        }
        let kind = t("Recent file");
        for path in sources.files {
            let text = format!("recent file {kind} {path}").to_lowercase();
            self.haystack.push((text, Entry::File { path }));
        }
        let kind = t("Custom command");
        for (index, name) in sources.custom {
            let text = format!("tools custom command {kind} {name}").to_lowercase();
            self.haystack.push((text, Entry::Custom { index, name }));
        }
        let kind = t("Plugin");
        for entry in sources.plugins {
            let text = format!("plugin {kind} {} {}", entry.plugin, entry.title).to_lowercase();
            self.haystack.push((text, Entry::Plugin(entry)));
        }
        if self.mode == PaletteMode::Files {
            return;
        }
        let menu = crate::commands::Menu::View.label();
        for (key, title) in sources.views {
            let text = format!("view {menu} {title}").to_lowercase();
            self.haystack.push((text, Entry::View(key, title)));
        }
        for (c, title) in sources.commands {
            let text = format!(
                "{} {} {} {} {} {}",
                c.menu.label(),
                c.submenu_text().unwrap_or(""),
                c.text(),
                c.submenu.unwrap_or(""),
                c.label,
                title
            )
            .to_lowercase();
            self.haystack.push((text, Entry::Command(c, title)));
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

    /// A typed absolute path or `~/…` (opened as a folder with Enter when nothing else matches).
    fn typed_path(&self, cx: &Context<Self>) -> Option<PathBuf> {
        let text = self.input.read(cx).text();
        let q = text.trim();
        let path = match q.strip_prefix('~') {
            Some(rest) => std::env::home_dir()?.join(rest.trim_start_matches(['/', '\\'])),
            None => PathBuf::from(q),
        };
        (self.mode != PaletteMode::Commands && path.is_absolute()).then_some(path)
    }

    fn input_event(&mut self, _: &Entity<TextInput>, e: &InputEvent, _: &mut Window, cx: &mut Context<Self>) {
        match e {
            InputEvent::Changed => {
                self.selected = 0;
                self.refilter(cx);
            }
            InputEvent::Submit => self.run_selected(cx),
            InputEvent::Cancel => cx.emit(PaletteEvent::Closed),
            InputEvent::Key("down") if self.selected + 1 < self.matches.len() => self.selected += 1,
            InputEvent::Key("up") => self.selected = self.selected.saturating_sub(1),
            InputEvent::Key("pagedown") => {
                self.selected = (self.selected + MAX_ROWS).min(self.matches.len().saturating_sub(1))
            }
            InputEvent::Key("pageup") => self.selected = self.selected.saturating_sub(MAX_ROWS),
            _ => {}
        }
        cx.notify();
    }

    fn run_selected(&mut self, cx: &mut Context<Self>) {
        let action = match self.matches.get(self.selected) {
            Some(&i) => Some(action(&self.haystack[i].1)),
            None => self.typed_path(cx).map(PaletteAction::Folder),
        };
        if let Some(action) = action {
            cx.emit(PaletteEvent::Action(action));
        }
    }

    /// Prefix (menu path, kind), label and right-aligned text of an entry.
    fn texts(entry: &Entry, second: bool) -> (String, String, Option<String>) {
        match entry {
            Entry::Command(cmd, title) => {
                let path = match cmd.submenu {
                    Some(_) => format!("{} › {} › ", cmd.menu.label(), cmd.submenu_text().unwrap_or("")),
                    None => format!("{} › ", cmd.menu.label()),
                };
                (path, title.clone(), cmd.shortcut_label_in(second))
            }
            Entry::Tab { title, path, .. } => (format!("{} › ", t("Tab")), title.clone(), Some(path.clone())),
            Entry::Folder { path, kind } => (format!("{} › ", t(kind)), path.clone(), None),
            Entry::Custom { name, .. } => (format!("{} › ", t("Custom command")), name.clone(), None),
            Entry::Plugin(p) => (format!("{} › ", p.plugin), p.title.clone(), p.shortcut.clone()),
            Entry::View(_, title) => (format!("{} › ", crate::commands::Menu::View.label()), title.clone(), None),
            Entry::File { path } => {
                let (folder, name) = match path.rfind(['/', '\\']) {
                    Some(i) => (&path[..i], &path[i + 1..]),
                    None => ("", path.as_str()),
                };
                (format!("{} › ", t("Recent file")), name.to_owned(), Some(folder.to_owned()))
            }
        }
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(Shared::get(cx).settings.theme, window);
        let mut list = div().flex().flex_col().mt(px(4.0));
        if self.matches.is_empty() {
            let text = match self.typed_path(cx) {
                Some(path) => filemar_core::tf!("Enter opens {}", path.display()),
                None => t("Nothing found").to_owned(),
            };
            list = list.child(div().px(px(8.0)).py(px(6.0)).text_color(p.text_secondary).child(text));
        }
        let first = self.selected.saturating_sub(MAX_ROWS - 1);
        for (row, &index) in self.matches.iter().enumerate().skip(first).take(MAX_ROWS) {
            let (prefix, label, right) = Self::texts(&self.haystack[index].1, self.second);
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
        Entry::Command(c, _) => PaletteAction::Run(c.id),
        Entry::Tab { index, .. } => PaletteAction::Tab(*index),
        Entry::Folder { path, .. } => PaletteAction::Folder(PathBuf::from(path)),
        Entry::File { path } => PaletteAction::File(PathBuf::from(path)),
        Entry::Custom { index, .. } => PaletteAction::Custom(*index),
        Entry::Plugin(p) => PaletteAction::Plugin(p.key.clone()),
        Entry::View(key, _) => PaletteAction::View(key.clone()),
    }
}

impl super::Root {
    /// Opens the palette in `mode`, or closes it when it already shows that mode.
    pub(super) fn toggle_palette(&mut self, mode: PaletteMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.as_ref().is_some_and(|(p, _)| p.read(cx).mode == mode) {
            self.close_palette(window, cx);
            return;
        }
        let mut sources = match mode {
            PaletteMode::Commands => {
                JumpSources { custom: custom_names(cx), plugins: plugin_entries(cx), ..Default::default() }
            }
            PaletteMode::Files => {
                let files = Shared::get(cx).session.recent_files.0.iter().take(30).cloned().collect();
                JumpSources { files, ..Default::default() }
            }
            PaletteMode::Jump => self.jump_sources(cx),
        };
        sources.second = self.second.is_some();
        if mode != PaletteMode::Files {
            let views = self.view_surface_choices(cx).into_iter();
            sources.views = views.map(|(key, title, _)| (key, title)).collect();
            let shown = COMMANDS.iter().filter(|c| self.command_shown(c.id, cx));
            sources.commands = shown.map(|c| (c, self.command_text(c.id, cx).to_string())).collect();
        }
        let palette = cx.new(|cx| CommandPalette::new(mode, sources, window, cx));
        let sub = cx.subscribe_in(&palette, window, |root, _, event: &PaletteEvent, window, cx| {
            root.close_palette(window, cx);
            if let PaletteEvent::Action(action) = event {
                root.palette_action(action, window, cx);
            }
        });
        self.palette = Some((palette, sub));
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.focus_list(window, cx);
        cx.notify();
    }

    fn jump_sources(&self, cx: &Context<Self>) -> JumpSources {
        let shared = Shared::get(cx);
        let mut sources = JumpSources::default();
        for (i, tab) in self.tabs.tabs.iter().enumerate() {
            sources.tabs.push((i, tab.short_title(cx).into_owned(), tab.path.to_string_lossy().into_owned()));
        }
        let s = &shared.settings;
        sources.folders.extend(s.favorites.iter().map(|f| (f.clone(), tr_mark!("Favorite"))));
        match &shared.pins.snapshot().folders {
            Some(pins) => {
                sources.folders.extend(pins.iter().map(|f| (f.to_string_lossy().into_owned(), tr_mark!("Pinned"))))
            }
            None => sources.folders.extend(s.pinned_folders.iter().map(|f| (f.clone(), tr_mark!("Pinned")))),
        }
        let current = self.tabs.active_tab().path.to_string_lossy();
        let case = shared.platform.path_case();
        sources
            .folders
            .extend(shared.session.recent_folders.menu(&current, 30, case).map(|f| (f.to_owned(), tr_mark!("Recent"))));
        sources.files.extend(shared.session.recent_files.0.iter().take(30).cloned());
        sources.custom = custom_names(cx);
        sources.plugins = plugin_entries(cx);
        sources
    }

    fn palette_action(&mut self, action: &PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            PaletteAction::Run(cmd) => self.run_command(*cmd, window, cx),
            PaletteAction::Tab(index) => self.activate_tab(*index, window, cx),
            PaletteAction::Folder(path) => {
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, cx| l.navigate(path.clone(), cx));
                }
            }
            PaletteAction::File(path) => {
                let (platform, path) = (Shared::get(cx).platform, path.clone());
                // Opening may block (file associations); never on the UI thread.
                std::thread::spawn(move || {
                    if let Err(e) = platform.open(&path, filemar_platform::ParentWindow(0)) {
                        crate::notice::error(filemar_core::tf!("Cannot open “{}”: {}", path.display(), e));
                    }
                });
            }
            PaletteAction::Custom(index) => self.run_custom_command(*index, cx),
            PaletteAction::Plugin(key) => self.run_plugin_command(key, None, cx),
            PaletteAction::View(key) => self.pick_view_surface(Some(key.clone()), window, cx),
        }
    }
}

/// Custom commands with a program: (index, name).
fn custom_names(cx: &gpui::App) -> Vec<(usize, String)> {
    let commands = &Shared::get(cx).settings.custom_commands;
    commands
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.program.trim().is_empty())
        .map(|(i, c)| (i, c.name.clone()))
        .collect()
}

/// The running plugins' commands.
fn plugin_entries(cx: &gpui::App) -> Vec<PluginEntry> {
    let shared = Shared::get(cx);
    let contributions = &shared.plugins.contributions;
    contributions
        .commands()
        .iter()
        .map(|c| PluginEntry {
            key: c.key.clone(),
            title: c.title.clone(),
            plugin: shared.plugins.name(&c.plugin),
            shortcut: contributions.shortcut(c, &shared.settings.shortcuts).map(crate::commands::keymap::label),
        })
        .collect()
}

/// Shows the palette centered below the title bar.
pub(super) fn overlay(palette: &Entity<CommandPalette>, window: &Window) -> impl IntoElement {
    let x = (window.viewport_size().width - px(WIDTH)) / 2.0;
    gpui::deferred(gpui::anchored().position(gpui::point(x, px(m::TITLE_BAR_HEIGHT + 16.0))).child(palette.clone()))
        .with_priority(1)
}
