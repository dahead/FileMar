//! Quick jump (Ctrl+P): open tabs, favorite, pinned and recent folders and every command in one searchable list.
//! Commands only (Ctrl+Shift+P): the ready commands with their menu path and shortcut. Arrow keys move, Enter runs,
//! Esc or a click outside closes. A typed path that exists as text ("~/x", "C:\x") can be opened directly.

use crate::commands::{COMMANDS, Cmd, Command};
use crate::theme::metrics as m;
use egui::{Align2, Key, Sense, Ui, vec2};
use std::path::PathBuf;

const WIDTH: f32 = 600.0;
const MAX_ROWS: usize = 12;

enum Entry {
    Command(&'static Command),
    Tab { index: usize, title: String, path: String },
    Folder { path: String, kind: &'static str },
    File { path: String },
    Custom { index: usize, name: String },
}

pub enum PaletteAction {
    Run(Cmd),
    Tab(usize),
    Folder(PathBuf),
    /// Open a recent file.
    File(PathBuf),
    /// Run custom command `usize`.
    Custom(usize),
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
}

#[derive(Default)]
pub struct CommandPalette {
    open: bool,
    query: String,
    selected: usize,
    /// Lowercase search text per entry, built when the palette opens.
    haystack: Vec<(String, Entry)>,
    matches: Vec<usize>,
    just_opened: bool,
    commands_only: bool,
    /// Recent files only (Go → Recent files).
    files_only: bool,
}

impl CommandPalette {
    /// Ctrl+Shift+P: commands only.
    pub fn toggle(&mut self, custom: Vec<(usize, String)>) {
        self.open_with(JumpSources { custom, ..Default::default() }, true);
    }

    /// Ctrl+P: tabs, folders and commands.
    pub fn toggle_jump(&mut self, sources: JumpSources) {
        self.files_only = false;
        self.open_with(sources, false);
    }

    /// Go → Recent files: the recently opened files only.
    pub fn toggle_files(&mut self, files: Vec<String>) {
        if self.open && self.files_only {
            self.open = false;
            return;
        }
        self.open = false;
        self.files_only = true;
        self.open_with(JumpSources { files, ..Default::default() }, false);
    }

    fn open_with(&mut self, sources: JumpSources, commands_only: bool) {
        if self.open && self.commands_only == commands_only {
            self.open = false;
            return;
        }
        if commands_only {
            self.files_only = false;
        }
        self.open = true;
        self.commands_only = commands_only;
        self.just_opened = true;
        self.query.clear();
        self.selected = 0;
        self.haystack.clear();
        for (index, title, path) in sources.tabs {
            let text = format!("tab {title} {path}").to_lowercase();
            self.haystack.push((text, Entry::Tab { index, title, path }));
        }
        for (path, kind) in sources.folders {
            let text = format!("{} {} {path}", kind, filemar_core::i18n::t(kind)).to_lowercase();
            self.haystack.push((text, Entry::Folder { path, kind }));
        }
        let kind = filemar_core::i18n::t("Recent file");
        for path in sources.files {
            let text = format!("recent file {kind} {path}").to_lowercase();
            self.haystack.push((text, Entry::File { path }));
        }
        let kind = filemar_core::i18n::t("Custom command");
        for (index, name) in sources.custom {
            let text = format!("tools custom command {kind} {name}").to_lowercase();
            self.haystack.push((text, Entry::Custom { index, name }));
        }
        for c in COMMANDS.iter().filter(|c| c.shown() && !self.files_only) {
            let text = format!(
                "{} {} {} {} {}",
                c.menu.label(),
                c.submenu_text().unwrap_or(""),
                c.text(),
                c.submenu.unwrap_or(""),
                c.label
            )
            .to_lowercase();
            self.haystack.push((text, Entry::Command(c)));
        }
        self.refilter();
    }

    fn refilter(&mut self) {
        let query = self.query.to_lowercase();
        self.matches.clear();
        let words: Vec<&str> = query.split_whitespace().collect();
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
    fn typed_path(&self) -> Option<PathBuf> {
        let q = self.query.trim();
        let path = match q.strip_prefix('~') {
            Some(rest) => std::env::home_dir()?.join(rest.trim_start_matches(['/', '\\'])),
            None => PathBuf::from(q),
        };
        (!self.commands_only && path.is_absolute()).then_some(path)
    }

    /// Shows the palette if open; returns what to do.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PaletteAction> {
        if !self.open {
            return None;
        }
        let mut run = None;
        let (up, down, enter, escape) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
            )
        });
        if escape {
            self.open = false;
            return None;
        }
        if down && self.selected + 1 < self.matches.len() {
            self.selected += 1;
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        if enter {
            run = match self.matches.get(self.selected) {
                Some(&i) => Some(action(&self.haystack[i].1)),
                None => self.typed_path().map(PaletteAction::Folder),
            };
        }

        let area = egui::Area::new(egui::Id::unique("command_palette"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, m::TITLE_BAR_HEIGHT + 16.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(8).show(ui, |ui| {
                    ui.set_width(WIDTH);
                    self.contents(ui, &mut run);
                });
            });
        // Click outside closes (not on the click that opened it).
        if !self.just_opened && area.response.clicked_elsewhere() {
            self.open = false;
        }
        self.just_opened = false;
        if run.is_some() {
            self.open = false;
        }
        run
    }

    fn contents(&mut self, ui: &mut Ui, run: &mut Option<PaletteAction>) {
        let hint = if self.commands_only {
            filemar_core::i18n::t("Type a command, e.g. theme dark")
        } else if self.files_only {
            filemar_core::i18n::t("Recently opened files – type to filter")
        } else {
            filemar_core::i18n::t("Go to a tab, folder or command – or type a path")
        };
        let edit = egui::TextEdit::singleline(&mut self.query)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(vec2(8.0, 7.0));
        let response = ui.add(edit);
        if self.just_opened {
            response.request_focus();
        }
        if response.changed() {
            self.selected = 0;
            self.refilter();
        }
        ui.add_space(4.0);
        if self.matches.is_empty() {
            match self.typed_path() {
                Some(path) => ui.weak(filemar_core::tf!("Enter opens {}", path.display())),
                None => ui.weak(filemar_core::i18n::t("Nothing found")),
            };
            return;
        }
        let first = self.selected.saturating_sub(MAX_ROWS - 1);
        for (row, &index) in self.matches.iter().enumerate().skip(first).take(MAX_ROWS) {
            let selected = row == self.selected;
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), m::MENU_ITEM_HEIGHT), Sense::click());
            let visuals = ui.visuals();
            if selected || resp.hovered() {
                let fill = if selected { visuals.selection.bg_fill } else { visuals.widgets.hovered.weak_bg_fill };
                ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
            }
            let text_color = visuals.text_color();
            let weak = visuals.weak_text_color();
            let font = egui::TextStyle::Body.resolve(ui.style());
            let left = rect.left_center() + vec2(8.0, 0.0);
            let painter = ui.painter().with_clip_rect(rect.shrink2(vec2(4.0, 0.0)));
            let entry = &self.haystack[index].1;
            let (prefix, label, right) = match entry {
                Entry::Command(cmd) => {
                    let path = match cmd.submenu {
                        Some(_) => format!("{} › {} › ", cmd.menu.label(), cmd.submenu_text().unwrap_or("")),
                        None => format!("{} › ", cmd.menu.label()),
                    };
                    (path, cmd.text().to_owned(), cmd.shortcut_label())
                }
                Entry::Tab { title, path, .. } => {
                    (format!("{} › ", filemar_core::i18n::t("Tab")), title.clone(), Some(path.clone()))
                }
                Entry::Folder { path, kind } => (format!("{} › ", filemar_core::i18n::t(kind)), path.clone(), None),
                Entry::Custom { name, .. } => {
                    (format!("{} › ", filemar_core::i18n::t("Custom command")), name.clone(), None)
                }
                Entry::File { path } => {
                    let (folder, name) = match path.rfind(['/', '\\']) {
                        Some(i) => (&path[..i], &path[i + 1..]),
                        None => ("", path.as_str()),
                    };
                    (format!("{} › ", filemar_core::i18n::t("Recent file")), name.to_owned(), Some(folder.to_owned()))
                }
            };
            let prefix_rect = painter.text(left, Align2::LEFT_CENTER, prefix, font.clone(), weak);
            painter.text(prefix_rect.right_center(), Align2::LEFT_CENTER, label, font.clone(), text_color);
            if let Some(right) = right {
                painter.text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, right, font, weak);
            }
            if resp.clicked() {
                *run = Some(action(entry));
            }
        }
    }
}

fn action(entry: &Entry) -> PaletteAction {
    match entry {
        Entry::Command(c) => PaletteAction::Run(c.id),
        Entry::Tab { index, .. } => PaletteAction::Tab(*index),
        Entry::Folder { path, .. } => PaletteAction::Folder(PathBuf::from(path)),
        Entry::File { path } => PaletteAction::File(PathBuf::from(path)),
        Entry::Custom { index, .. } => PaletteAction::Custom(*index),
    }
}
