//! The search box at the right end of the navigation bar (like Explorer's) and the quick filter chips below it.
//! The box has three scopes: filter this folder (per keystroke), search subfolders by name and search file contents
//! (both start shortly after typing stops, or at once with Enter). Esc clears it.

mod chips;

pub use chips::chips_bar;

use crate::commands::{Cmd, Command};
use crate::list::{FileList, Scope};
use crate::theme::{self, Palette, metrics as m};
use egui::{Color32, Key, Rect, Sense, Stroke, Ui, pos2, vec2};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;

/// Window-level state of the search UI.
#[derive(Default)]
pub struct FindUi {
    /// The search box had the keyboard in the last frame.
    pub box_focused: bool,
    /// The chips bar stays while it is used (a chip menu open, the pointer over it).
    pub bar_hovered: bool,
    /// The bar was shown in the last frame (a chip's menu keeps it open).
    pub bar_was_shown: bool,
    /// The quick filter button of the command bar keeps the chips bar open.
    pub bar_pinned: bool,
}

impl FindUi {
    /// Whether the chips bar is shown for `list`.
    pub fn wants_bar(&self, ctx: &egui::Context, list: &FileList) -> bool {
        list.find().is_active()
            || self.bar_pinned
            || list.search_scope().is_some()
            || self.box_focused
            || self.bar_hovered
            || (self.bar_was_shown && egui::Popup::is_any_open(ctx))
    }
}

/// Width of the search box in a navigation bar of `width`.
pub fn box_width(width: f32) -> f32 {
    (width * m::FIND_BOX_SHARE).clamp(m::FIND_BOX_MIN_WIDTH, m::FIND_BOX_MAX_WIDTH)
}

fn placeholder(scope: Scope) -> &'static str {
    match scope {
        Scope::Folder => t("Filter, e.g. *.jpg"),
        Scope::Subfolders => t("Search subfolders"),
        Scope::Contents => t("Search file contents"),
    }
}

fn scope_command(scope: Scope) -> Cmd {
    match scope {
        Scope::Folder => Cmd::Filter,
        Scope::Subfolders => Cmd::SearchSubfolders,
        Scope::Contents => Cmd::SearchContents,
    }
}

/// Draws the search box into `rect` and applies what was typed to `list`.
pub fn search_box(ui: &mut Ui, rect: Rect, list: &mut FileList, state: &mut FindUi, settings: &Settings) {
    let p = theme::palette(settings.theme, ui);
    let id = ui.scope_id().with("find_box");
    let focused = ui.memory(|mem| mem.has_focus(id));
    let border = if focused { p.accent } else { p.divider };
    ui.painter().rect_filled(rect, m::RADIUS_CONTROL, p.content);
    ui.painter().rect_stroke(rect, m::RADIUS_CONTROL, Stroke::new(1.0, border), egui::StrokeKind::Inside);

    // Scope button with the magnifier.
    let scope_rect = Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(34.0, rect.height() - 4.0));
    let scope_resp = ui.interact(scope_rect, id.with("scope"), Sense::click());
    hover_fill(ui, scope_rect, &scope_resp, p);
    magnifier(ui, scope_rect.center() - vec2(3.0, 0.0), p.text_secondary);
    chevron(ui, scope_rect.center() + vec2(10.0, 1.0), p.text_tertiary);
    let scope = list.find().scope;
    let mut new_scope = None;
    egui::Popup::menu(&scope_resp).width(240.0).show(|ui| {
        ui.label(egui::RichText::new(t("Search in")).small().weak());
        for s in [Scope::Folder, Scope::Subfolders, Scope::Contents] {
            let shortcut = Command::get(scope_command(s)).shortcut_label();
            let button = egui::Button::selectable(s == scope, s.label()).shortcut_text(shortcut.unwrap_or_default());
            if ui.add(button).clicked() {
                new_scope = Some(s);
                ui.close();
            }
        }
    });
    scope_resp.on_hover_text(filemar_core::tf!("Search in: {}", scope.label()));
    if let Some(s) = new_scope {
        list.set_find_scope(s, settings);
        list.focus_find(s, settings);
    }

    // Right end: busy spinner and the clear button.
    let mut right = rect.right() - 4.0;
    let has_text = !list.find().text.is_empty();
    if has_text {
        let clear = Rect::from_center_size(pos2(right - 12.0, rect.center().y), vec2(24.0, 24.0));
        let resp = ui.interact(clear, id.with("clear"), Sense::click());
        hover_fill(ui, clear, &resp, p);
        cross(ui, clear.center(), if resp.hovered() { p.text } else { p.text_secondary });
        if resp.on_hover_text(format!("{}  Esc", t("Clear"))).clicked() {
            list.clear_find(settings);
        }
        right = clear.left();
    }
    if list.is_search_running() {
        let spin = Rect::from_center_size(pos2(right - 10.0, rect.center().y), vec2(14.0, 14.0));
        ui.put(spin, egui::Spinner::new().size(14.0).color(p.text_secondary));
        right = spin.left() - 4.0;
    }

    let field_rect = Rect::from_min_max(pos2(scope_rect.right() + 2.0, rect.top()), pos2(right, rect.bottom()));
    let mut text = list.find().text.clone();
    let edit = egui::TextEdit::singleline(&mut text)
        .id(id)
        .frame(egui::Frame::NONE)
        .desired_width(field_rect.width())
        .hint_text(egui::RichText::new(placeholder(list.find().scope)).color(p.text_tertiary));
    let response = ui.put(field_rect.shrink2(vec2(0.0, 4.0)), edit);
    if list.take_find_focus() {
        response.request_focus();
    }
    let now = ui.input(|i| i.time);
    if response.changed() {
        list.set_find_text(&text, now, settings);
    }
    if response.has_focus() {
        let (escape, down) = ui.input_mut(|i| {
            (i.consume_key(egui::Modifiers::NONE, Key::Escape), i.consume_key(egui::Modifiers::NONE, Key::ArrowDown))
        });
        if escape {
            if list.find().is_active() || list.search_scope().is_some() {
                list.clear_find(settings);
            } else {
                response.surrender_focus();
            }
        }
        if down {
            response.surrender_focus();
            list.focus_items();
        }
    }
    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        list.submit_find(settings);
        list.focus_find(list.find().scope, settings);
    }
    state.box_focused = response.has_focus();
}

fn hover_fill(ui: &Ui, rect: Rect, resp: &egui::Response, p: &Palette) {
    let t = if resp.is_pointer_button_down_on() {
        0.12
    } else if resp.hovered() {
        0.07
    } else {
        return;
    };
    ui.painter().rect_filled(rect, m::RADIUS_CONTROL, theme::mix(p.content, p.text, t));
}

fn magnifier(ui: &Ui, c: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    ui.painter().circle_stroke(c + vec2(-1.5, -1.5), 4.5, stroke);
    ui.painter().line_segment([c + vec2(1.8, 1.8), c + vec2(5.5, 5.5)], stroke);
}

pub(crate) fn chevron(ui: &Ui, c: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.2, color);
    ui.painter().line_segment([c + vec2(-3.0, -1.5), c + vec2(0.0, 1.5)], stroke);
    ui.painter().line_segment([c + vec2(0.0, 1.5), c + vec2(3.0, -1.5)], stroke);
}

pub(crate) fn cross(ui: &Ui, c: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    let s = 4.0;
    ui.painter().line_segment([c + vec2(-s, -s), c + vec2(s, s)], stroke);
    ui.painter().line_segment([c + vec2(-s, s), c + vec2(s, -s)], stroke);
}

/// "Searching subfolders … 120 found", "120 found in 0.8 s", "12 of 340 items": the summary at the right end
/// of the chips bar.
fn summary(list: &FileList, out: &mut String) {
    use crate::list::format::{decimal, thousands};
    out.clear();
    let shown = list.shown_count();
    match list.search_scope() {
        Some(scope) => {
            let running = list.is_search_running();
            if running {
                out.push_str(t(if scope == Scope::Contents {
                    "Searching file contents … "
                } else {
                    "Searching … "
                }));
            }
            thousands(shown as u64, out);
            out.push_str(t(if shown == 1 { " result" } else { " results" }));
            if let Some(elapsed) = list.search_elapsed() {
                let mut secs = String::new();
                decimal(elapsed.as_secs_f64(), 1, &mut secs);
                out.push_str(&filemar_core::tf!(" in {} s", secs));
            }
        }
        None if list.find().is_active() => {
            let (mut shown_text, mut total) = (String::new(), String::new());
            thousands(shown as u64, &mut shown_text);
            thousands(list.unfiltered_count() as u64, &mut total);
            out.push_str(&filemar_core::tf!("{} of {} items", shown_text, total));
        }
        None => {}
    }
}
