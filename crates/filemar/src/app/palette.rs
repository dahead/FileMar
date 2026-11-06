//! Command palette (Ctrl+Shift+P): every ready command, searchable by name and menu, with its shortcut.
//! Arrow keys move, Enter runs, Esc or a click outside closes.

use crate::commands::{COMMANDS, Cmd, Command};
use crate::theme::metrics as m;
use egui::{Align2, Key, Sense, Ui, vec2};

const WIDTH: f32 = 560.0;
const MAX_ROWS: usize = 12;

#[derive(Default)]
pub struct CommandPalette {
    open: bool,
    query: String,
    selected: usize,
    /// Lowercase "menu submenu label" per ready command, built when the palette opens.
    haystack: Vec<(String, &'static Command)>,
    matches: Vec<&'static Command>,
    just_opened: bool,
}

impl CommandPalette {
    pub fn toggle(&mut self) {
        if self.open {
            self.open = false;
            return;
        }
        self.open = true;
        self.just_opened = true;
        self.query.clear();
        self.selected = 0;
        self.haystack = COMMANDS
            .iter()
            .filter(|c| c.ready)
            .map(|c| {
                let text = format!("{} {} {}", c.menu.label(), c.submenu.unwrap_or(""), c.label).to_lowercase();
                (text, c)
            })
            .collect();
        self.refilter();
    }

    fn refilter(&mut self) {
        let query = self.query.to_lowercase();
        self.matches.clear();
        self.matches.extend(
            self.haystack
                .iter()
                .filter(|(text, _)| query.split_whitespace().all(|w| text.contains(w)))
                .map(|(_, c)| *c),
        );
        self.selected = self.selected.min(self.matches.len().saturating_sub(1));
    }

    /// Shows the palette if open; returns the command to run.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Cmd> {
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
            run = self.matches.get(self.selected).map(|c| c.id);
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

    fn contents(&mut self, ui: &mut Ui, run: &mut Option<Cmd>) {
        let edit = egui::TextEdit::singleline(&mut self.query)
            .hint_text("Type a command, e.g. theme dark")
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
            ui.weak("No matching command");
            return;
        }
        let ctx = ui.ctx().clone();
        let first = self.selected.saturating_sub(MAX_ROWS - 1);
        for (row, cmd) in self.matches.iter().enumerate().skip(first).take(MAX_ROWS) {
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
            let path = match cmd.submenu {
                Some(sub) => format!("{} › {} › ", cmd.menu.label(), sub),
                None => format!("{} › ", cmd.menu.label()),
            };
            let path_rect = ui.painter().text(left, Align2::LEFT_CENTER, path, font.clone(), weak);
            ui.painter().text(path_rect.right_center(), Align2::LEFT_CENTER, cmd.label, font.clone(), text_color);
            if let Some(shortcut) = cmd.shortcut {
                let text = ctx.format_shortcut(&shortcut);
                ui.painter().text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, text, font, weak);
            }
            if resp.clicked() {
                *run = Some(cmd.id);
            }
        }
    }
}
