//! The terminal area of a tab: a strip with the tab's shells (switch, close, add, arrange) above the active shell.
//! The shell gets the keyboard focus when clicked and gives it up when the user clicks elsewhere in the window.

use super::colors::Colors;
use super::tab::TabTerminals;
use super::{input, view};
use crate::theme::{self, Palette, metrics as m};
use egui::{Color32, EventFilter, Id, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use filemar_core::i18n::t;
use filemar_core::terminal::MouseMode;
use filemar_core::terminal::shell::ShellInfo;
use filemar_platform::Platform;
use filemar_platform::pty::PtySize;

/// What the user asked for in the terminal area; the app carries it out.
pub enum AreaAction {
    Activate(usize),
    Close(usize),
    /// A new shell of this kind (`None`: the default shell) in this tab.
    New(Option<String>),
    Restart(usize),
    /// Move session `index` into a tab of its own.
    ToTab(usize),
    /// Move session `index` of a shell tab back below the list of a folder tab.
    ToFolderTab(usize),
    Hide,
    ToggleBelow,
    Copy(String),
    RequestPaste,
    ClearHistory(usize),
}

pub struct AreaEnv<'a> {
    pub platform: &'static dyn Platform,
    pub shells: Option<&'a [ShellInfo]>,
    pub palette: &'static Palette,
    /// Tooltip texts with shortcuts from the command registry.
    pub hide_tip: &'a str,
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Plus,
    Close,
    Below,
    Beside,
    Hide,
}

/// Draws the terminal area into `ui`'s whole rectangle.
pub fn show(ui: &mut Ui, terms: &mut TabTerminals, env: &AreaEnv, actions: &mut Vec<AreaAction>) {
    let full = ui.max_rect();
    // A shell tab with a single shell needs no strip: the tab itself names the shell (new shells: Shell menu).
    let strip_height = if terms.shell_tab && terms.sessions.len() < 2 { 0.0 } else { m::TERMINAL_STRIP_HEIGHT };
    let strip = Rect::from_min_size(full.min, vec2(full.width(), strip_height));
    let view_rect = full.with_min_y(strip.bottom());
    if strip_height > 0.0 {
        let focused = terms.active_session().is_some_and(|s| ui.memory(|mem| mem.has_focus(s.widget_id())));
        let mut strip_ui = ui.new_child(UiBuilder::new().max_rect(strip));
        strip_bar(&mut strip_ui, terms, env, focused, actions);
    }
    let ctx = ui.ctx().clone();
    let shell_tab = terms.shell_tab;
    let Some(s) = terms.active_session_mut() else { return };
    let id = s.widget_id();
    let response = ui.interact(view_rect, id, Sense::click_and_drag());
    let (_, cell) = view::metrics(&ctx);
    let (cols, rows) = view::grid_size(view_rect, cell);
    let size = PtySize { cols, rows };
    if s.view.size != Some(size) {
        if s.started() {
            s.resize(size);
        }
        s.view.size = Some(size);
    }
    s.ensure_started(&ctx, env.platform, env.shells, size);
    focus(ui, &response, id, full);
    let focused = ui.memory(|mem| mem.has_focus(id));
    let colors = Colors::new(env.palette);
    view::paint(&ui.painter_at(view_rect), view_rect, s, &colors, focused);
    input::pointer(ui, &response, s);
    let reporting = s.modes().mouse != MouseMode::Off && !ui.input(|i| i.modifiers.shift);
    if reporting {
        return;
    }
    let index = terms.active;
    let selection = terms.active_session().and_then(|s| s.view.selection.map(|sel| (sel, s)));
    let copy_text = selection.map(|(sel, s)| {
        let (a, b) = sel.range();
        s.term().text(a, b)
    });
    response.context_menu(|ui| {
        ui.set_min_width(m::MENU_MIN_WIDTH);
        if ui
            .add_enabled(
                copy_text.is_some(),
                egui::Button::new(t("Copy")).shortcut_text(crate::commands::keymap::label(
                    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT), egui::Key::C),
                )),
            )
            .clicked()
        {
            actions.extend(copy_text.clone().map(AreaAction::Copy));
        }
        if ui
            .add(egui::Button::new(t("Paste")).shortcut_text(crate::commands::keymap::label(
                egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::V),
            )))
            .clicked()
        {
            actions.push(AreaAction::RequestPaste);
        }
        ui.separator();
        session_menu(ui, index, shell_tab, actions);
        if ui.button(t("Clear scrollback")).clicked() {
            actions.push(AreaAction::ClearHistory(index));
        }
    });
    if response.context_menu_opened() || !actions.is_empty() {
        ui.memory_mut(|mem| mem.request_focus(id));
    }
}

/// Keyboard focus: taken on a press in the view, given up on a press elsewhere in the window (not on a popup).
fn focus(ui: &Ui, response: &egui::Response, id: Id, area: Rect) {
    let press = ui.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None });
    if let Some(pos) = press {
        let on_popup = ui.ctx().layer_id_at(pos).is_some_and(|l| l.order > egui::Order::Middle);
        if response.hovered() {
            response.request_focus();
        } else if !area.contains(pos) && !on_popup {
            ui.memory_mut(|mem| mem.surrender_focus(id));
        }
    }
    if ui.memory(|mem| mem.has_focus(id)) {
        // Tab, arrows and Escape belong to the shell, not to egui's focus navigation.
        let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
        ui.memory_mut(|mem| mem.set_focus_lock_filter(id, filter));
    }
}

fn session_menu(ui: &mut Ui, index: usize, shell_tab: bool, actions: &mut Vec<AreaAction>) {
    if ui.button(t("Restart shell")).clicked() {
        actions.push(AreaAction::Restart(index));
    }
    if !shell_tab && ui.button(t("Move shell to new tab")).clicked() {
        actions.push(AreaAction::ToTab(index));
    }
    if shell_tab && ui.button(t("Move shell to folder tab")).clicked() {
        actions.push(AreaAction::ToFolderTab(index));
    }
    if ui.button(t("Close shell")).clicked() {
        actions.push(AreaAction::Close(index));
    }
}

/// The strip: one pill per shell (title, close button), "+" for a new shell, arrangement buttons on the right.
fn strip_bar(ui: &mut Ui, terms: &TabTerminals, env: &AreaEnv, focused: bool, actions: &mut Vec<AreaAction>) {
    let p = env.palette;
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0.0, p.layer);
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.divider));
    if focused {
        ui.painter().hline(rect.x_range(), rect.top() + 1.0, Stroke::new(2.0, p.accent));
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let h = m::TERMINAL_STRIP_HEIGHT - 8.0;
    let cy = rect.center().y;
    // Buttons on the right first, so the pills know where to stop.
    let mut right = rect.right() - 6.0;
    let mut button = |ui: &mut Ui, g: Glyph, tip: &str| {
        let r = Rect::from_center_size(pos2(right - h / 2.0, cy), vec2(h, h));
        right -= h + 2.0;
        icon_button(ui, r, g, tip, p)
    };
    if !terms.shell_tab {
        if button(ui, Glyph::Hide, env.hide_tip).clicked() {
            actions.push(AreaAction::Hide);
        }
        let (g, tip) = if terms.below {
            (Glyph::Beside, t("Show shells beside the list"))
        } else {
            (Glyph::Below, t("Show shells below the list"))
        };
        if button(ui, g, tip).clicked() {
            actions.push(AreaAction::ToggleBelow);
        }
    }
    let mut x = rect.left() + 6.0;
    for (i, s) in terms.sessions.iter().enumerate() {
        let title = s.title();
        let galley = ui.painter().layout_no_wrap(title, font.clone(), p.text);
        let text_w = galley.size().x.min(m::TERMINAL_PILL_MAX_TEXT);
        let w = m::TAB_PAD + text_w + 4.0 + h * 0.8 + 4.0;
        if x + w > right - h {
            break;
        }
        let pill = Rect::from_min_size(pos2(x, cy - h / 2.0), vec2(w, h));
        let resp = ui.interact(pill, Id::unique(("terminal_pill", s.id)), Sense::click());
        let active = i == terms.active;
        let fill = if active {
            p.content
        } else if resp.hovered() {
            theme::mix(p.layer, p.text, 0.08)
        } else {
            p.layer
        };
        ui.painter().rect_filled(pill, m::RADIUS_CONTROL, fill);
        let text_rect = Rect::from_min_size(pos2(x + m::TAB_PAD, cy - galley.size().y / 2.0), vec2(text_w, h));
        ui.painter().with_clip_rect(text_rect).galley(text_rect.min, galley, p.text);
        let close = Rect::from_center_size(pos2(pill.right() - 4.0 - h * 0.4, cy), vec2(h * 0.8, h * 0.8));
        let close_resp = if active || resp.hovered() || ui.rect_contains_pointer(close) {
            Some(icon_button(ui, close, Glyph::Close, t("Close shell"), p))
        } else {
            None
        };
        if close_resp.as_ref().is_some_and(|r| r.clicked()) || resp.middle_clicked() {
            actions.push(AreaAction::Close(i));
        } else if resp.clicked() {
            actions.push(AreaAction::Activate(i));
        }
        let shell_tab = terms.shell_tab;
        resp.context_menu(|ui| {
            ui.set_min_width(m::MENU_MIN_WIDTH);
            session_menu(ui, i, shell_tab, actions);
        });
        x += w + 4.0;
    }
    let plus = Rect::from_center_size(pos2(x + h / 2.0, cy), vec2(h, h));
    let resp = icon_button(ui, plus, Glyph::Plus, t("New shell (right-click: choose)"), p);
    if resp.clicked() {
        actions.push(AreaAction::New(None));
    }
    resp.context_menu(|ui| {
        ui.set_min_width(m::MENU_MIN_WIDTH);
        for shell in env.shells.unwrap_or(&[]) {
            if ui.button(&shell.name).clicked() {
                actions.push(AreaAction::New(Some(shell.id.clone())));
            }
        }
    });
}

fn icon_button(ui: &mut Ui, rect: Rect, g: Glyph, tip: &str, p: &Palette) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(("terminal_icon", g as u8, rect.min.x as i32)), Sense::click());
    let fill = match (resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, _) => Some(theme::mix(p.layer, p.text, 0.05)),
        (false, true) => Some(theme::mix(p.layer, p.text, 0.10)),
        _ => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
    }
    glyph(ui, rect.center(), g, p.text);
    resp.on_hover_text(tip)
}

fn glyph(ui: &Ui, c: Pos2, g: Glyph, color: Color32) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.3, color);
    let s = 5.0;
    let line = |a: egui::Vec2, b: egui::Vec2| painter.line_segment([c + a, c + b], stroke);
    match g {
        Glyph::Plus => {
            line(vec2(-s, 0.0), vec2(s, 0.0));
            line(vec2(0.0, -s), vec2(0.0, s));
        }
        Glyph::Close => {
            let s = 3.5;
            line(vec2(-s, -s), vec2(s, s));
            line(vec2(-s, s), vec2(s, -s));
        }
        Glyph::Below | Glyph::Beside => {
            let r = Rect::from_center_size(c, vec2(2.0 * s + 2.0, 2.0 * s));
            painter.rect_stroke(r, 1.5, stroke, egui::StrokeKind::Middle);
            if g == Glyph::Below {
                painter.hline(r.x_range(), c.y + 1.0, stroke);
            } else {
                painter.vline(c.x + 1.0, r.y_range(), stroke);
            }
        }
        Glyph::Hide => {
            line(vec2(-4.0, -2.0), vec2(0.0, 2.0));
            line(vec2(0.0, 2.0), vec2(4.0, -2.0));
        }
    }
}
