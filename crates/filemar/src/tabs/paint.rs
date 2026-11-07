//! Painting of the tab bar: tabs (Chrome/Firefox style: the active tab joins the navigation bar below it), group
//! chips with the continuous group line, the dragged ghost and the new-tab button.

use super::{Group, Tab};
use crate::icons::Icons;
use crate::theme::{self, Palette, metrics as m};
use egui::text::{LayoutJob, TextWrapping};
use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, TextStyle, Ui, pos2, vec2};
use filemar_core::folder_colors::Rgb;
use filemar_core::settings::Settings;

pub(super) struct TabLook {
    pub active: bool,
    pub hovered: bool,
    pub close: Option<CloseLook>,
    /// Color of the tab's group.
    pub group: Option<Color32>,
    /// Draw the separator at the right edge (between two inactive, unhovered tabs).
    pub separator: bool,
    /// Painted while dragged (slightly transparent when detached).
    pub opacity: f32,
}

#[derive(Clone, Copy)]
pub(super) struct CloseLook {
    pub rect: Rect,
    pub hovered: bool,
    pub pressed: bool,
}

/// Close button area of a tab painted in `rect`.
pub(super) fn close_rect(rect: Rect) -> Rect {
    let c = pos2(rect.right() - m::TAB_PAD - m::TAB_CLOSE_SIZE / 2.0 + 4.0, rect.center().y);
    Rect::from_center_size(c, vec2(m::TAB_CLOSE_SIZE, m::TAB_CLOSE_SIZE))
}

/// Folder color of a tab's folder (own or inherited).
pub(super) fn folder_color(tab: &Tab, settings: &Settings) -> Option<Rgb> {
    if settings.folder_colors.is_empty() {
        return None;
    }
    settings.folder_colors.inherited(&tab.path)
}

pub(super) fn tab(ui: &Ui, rect: Rect, tab: &Tab, look: &TabLook, icons: &mut Icons, p: &Palette, settings: &Settings) {
    let painter = ui.painter().with_clip_rect(rect.expand2(vec2(0.0, 1.0)));
    let fade = |c: Color32| c.gamma_multiply(look.opacity);
    let top = CornerRadius { nw: m::TAB_RADIUS, ne: m::TAB_RADIUS, sw: 0, se: 0 };
    let folder = if tab.terms.shell_tab { None } else { folder_color(tab, settings) };
    // Inactive tabs are tinted in their group's color, else in their folder's color (like FileMan).
    let tint = match (look.group, folder) {
        (Some(group), _) => Some(group.gamma_multiply(m::TAB_GROUP_TINT)),
        (None, Some(c)) => Some(Color32::from_rgb(c.0, c.1, c.2).gamma_multiply(m::TAB_FOLDER_TINT)),
        (None, None) => None,
    };
    if look.active {
        painter.rect_filled(rect, top, fade(p.layer));
        // Outline on top and sides (the bottom edge lies outside the clip, so the tab joins the bar below) and a
        // bar along the top in the group color (accent outside groups): active at a glance, membership too.
        let outline = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() + 4.0));
        painter.rect_stroke(outline, top, Stroke::new(1.0, fade(p.divider)), StrokeKind::Inside);
        let r = m::TAB_RADIUS as f32;
        let bar = Rect::from_min_max(pos2(rect.left() + r, rect.top()), pos2(rect.right() - r, rect.top() + 2.0));
        painter.rect_filled(bar, 1, fade(look.group.unwrap_or(p.accent)));
    } else if look.hovered {
        painter.rect_filled(rect.shrink2(vec2(2.0, 3.0)), m::TAB_RADIUS, fade(theme::mix(p.window, p.text, 0.07)));
    } else if let Some(tint) = tint {
        painter.rect_filled(rect.shrink2(vec2(2.0, 3.0)), m::TAB_RADIUS, tint.gamma_multiply(look.opacity));
    }
    if look.separator {
        let x = rect.right() - 0.5;
        let h = rect.height() * 0.25;
        painter.line_segment([pos2(x, rect.center().y - h), pos2(x, rect.center().y + h)], Stroke::new(1.0, p.divider));
    }
    let mut x = rect.left() + m::TAB_PAD;
    let icon_rect = Rect::from_center_size(pos2(x + m::ICON_SMALL / 2.0, rect.center().y), vec2(16.0, 16.0));
    if tab.is_loading() {
        egui::Spinner::new().size(14.0).color(p.text_secondary).paint_at(ui, icon_rect);
    } else if tab.terms.shell_tab {
        prompt_icon(&painter, icon_rect, fade(p.text));
    } else {
        let px = (m::ICON_SMALL * ui.ctx().pixels_per_point()).round() as u32;
        let icon = match folder {
            Some(color) => icons.folder_icon(color, px),
            None => icons.type_icon("", true, px),
        };
        if let Some(icon) = icon {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            painter.image(icon.id, icon_rect, uv, fade(Color32::WHITE));
        }
    }
    x += m::ICON_SMALL + m::ICON_GAP;
    let right = match look.close {
        Some(c) => c.rect.left() - 2.0,
        None => rect.right() - m::TAB_PAD,
    };
    if right - x > 8.0 {
        let font = TextStyle::Body.resolve(ui.style());
        let color = if look.active { p.text } else { p.text_secondary };
        text_truncated(&painter, &tab.title(), font, fade(color), pos2(x, rect.center().y), right - x);
    }
    if let Some(close) = look.close {
        let fill = match (close.pressed, close.hovered) {
            (true, _) => theme::mix(p.layer, p.text, 0.08),
            (false, true) => theme::mix(p.layer, p.text, 0.14),
            _ => Color32::TRANSPARENT,
        };
        painter.rect_filled(close.rect, m::RADIUS_CONTROL, fill);
        let c = close.rect.center();
        let s = 4.0;
        let stroke = Stroke::new(1.2, fade(if close.hovered { p.text } else { p.text_secondary }));
        painter.line_segment([c + vec2(-s, -s), c + vec2(s, s)], stroke);
        painter.line_segment([c + vec2(-s, s), c + vec2(s, -s)], stroke);
    }
}

/// One line of text cut with "…" at `max_width`.
fn text_truncated(painter: &Painter, text: &str, font: FontId, color: Color32, left_center: Pos2, max_width: f32) {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(max_width);
    let galley = painter.layout_job(job);
    let pos = pos2(left_center.x, left_center.y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
}

/// Width of a group chip (including its margins) for `group` with `count` members.
pub(super) fn chip_width(ui: &Ui, group: &Group, count: usize) -> f32 {
    let label = chip_label(group, count);
    if label.is_empty() {
        return m::GROUP_CHIP_DOT + 2.0 * m::GROUP_CHIP_MARGIN;
    }
    let font = TextStyle::Small.resolve(ui.style());
    let width = ui.ctx().fonts_mut(|f| f.layout_no_wrap(label, font, Color32::WHITE).size().x);
    width.max(m::GROUP_CHIP_DOT - 2.0 * m::GROUP_CHIP_PAD) + 2.0 * (m::GROUP_CHIP_PAD + m::GROUP_CHIP_MARGIN)
}

fn chip_label(group: &Group, count: usize) -> String {
    match (group.name.is_empty(), group.collapsed) {
        (true, false) => String::new(),
        (true, true) => count.to_string(),
        (false, false) => group.name.clone(),
        (false, true) => format!("{}  {count}", group.name),
    }
}

/// Paints the chip in its slot `slot` (which includes the margins).
pub(super) fn chip(ui: &Ui, slot: Rect, group: &Group, count: usize, hovered: bool, opacity: f32) {
    let rect =
        Rect::from_center_size(slot.center(), vec2(slot.width() - 2.0 * m::GROUP_CHIP_MARGIN, m::GROUP_CHIP_HEIGHT));
    if rect.width() < 2.0 {
        return;
    }
    let base = super::menu::rgb(group.color);
    let fill = if hovered { theme::mix(base, Color32::WHITE, 0.15) } else { base };
    let painter = ui.painter().with_clip_rect(slot);
    painter.rect_filled(rect, m::GROUP_CHIP_HEIGHT / 2.0, fill.gamma_multiply(opacity));
    let label = chip_label(group, count);
    if !label.is_empty() {
        // Dark text on light colors (yellow), white on the others.
        let luma = 0.299 * base.r() as f32 + 0.587 * base.g() as f32 + 0.114 * base.b() as f32;
        let text = if luma > 165.0 { Color32::from_rgb(0x1A, 0x1A, 0x1A) } else { Color32::WHITE };
        let font = TextStyle::Small.resolve(ui.style());
        painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text.gamma_multiply(opacity));
    }
}

/// The group line under a chip and its member tabs.
pub(super) fn group_line(ui: &Ui, x0: f32, x1: f32, y: f32, color: Color32) {
    if x1 - x0 < 1.0 {
        return;
    }
    let rect = Rect::from_min_max(pos2(x0 + m::GROUP_CHIP_MARGIN, y - m::GROUP_LINE), pos2(x1, y));
    ui.painter().rect_filled(rect, 1.0, color);
}

/// The "+" button; returns true when clicked.
pub(super) fn new_tab_button(ui: &mut Ui, rect: Rect, p: &Palette) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with("new_tab"), egui::Sense::click());
    let fill = match (resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, _) => theme::mix(p.window, p.text, 0.05),
        (false, true) => theme::mix(p.window, p.text, 0.09),
        _ => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
    let c = rect.center();
    let stroke = Stroke::new(1.2, p.text_secondary);
    ui.painter().line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], stroke);
    ui.painter().line_segment([c + vec2(0.0, -6.0), c + vec2(0.0, 6.0)], stroke);
    resp.on_hover_text(format!("{}  Ctrl+T", filemar_core::i18n::t("New tab"))).clicked()
}

/// Icon of a shell tab: a prompt (`>_`) in a rounded frame.
fn prompt_icon(painter: &egui::Painter, r: Rect, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    let r = r.shrink(1.0);
    painter.rect_stroke(r, 2.5, stroke, egui::StrokeKind::Inside);
    let (x, y) = (r.left() + 4.0, r.center().y);
    painter.line_segment([pos2(x, y - 3.0), pos2(x + 3.0, y)], stroke);
    painter.line_segment([pos2(x + 3.0, y), pos2(x, y + 3.0)], stroke);
    painter.line_segment([pos2(x + 5.0, y + 3.5), pos2(r.right() - 3.5, y + 3.5)], stroke);
}
