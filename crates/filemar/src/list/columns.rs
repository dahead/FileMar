//! Columns of the details view: arrangement from the settings, and the header – click sorts, dragging a border
//! resizes, dragging a header reorders (the others show the insertion point), right-click shows/hides columns.

use super::show::Frame;
use super::{Env, FileList, Scope};
use crate::theme::{metrics as m, mix};
use egui::{Align2, Checkbox, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use filemar_core::i18n::t;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::{Column, Settings};

#[derive(Default)]
pub(super) struct HeaderState {
    /// Shown columns: (column, x offset from the left content edge, width).
    pub cols: Vec<(Column, f32, f32)>,
    /// Column being dragged to a new position, with the pointer offset inside it.
    drag: Option<(Column, f32)>,
}

impl HeaderState {
    pub fn total_width(&self) -> f32 {
        self.cols.last().map_or(0.0, |&(_, x, w)| x + w)
    }
}

/// Lays out the visible columns (the status column only in cloud folders; search results get "Folder" and, for a
/// full-text search, "Match" right after the name).
pub(super) fn arrange(h: &mut HeaderState, settings: &Settings, cloud: bool, git: bool, search: Option<Scope>) {
    h.cols.clear();
    let mut x = 0.0;
    let mut push = |c: Column, h: &mut HeaderState| {
        let w = settings.column_widths.get(c.id()).copied().unwrap_or_else(|| default_width(c));
        h.cols.push((c, x, w));
        x += w;
    };
    for &c in &settings.columns {
        match c {
            Column::Status if !cloud => continue,
            Column::Git if !git => continue,
            Column::Folder | Column::Match => continue,
            _ => push(c, h),
        }
        if c == Column::Name && search.is_some() {
            if search == Some(Scope::Contents) {
                push(Column::Match, h);
            }
            push(Column::Folder, h);
        }
    }
}

fn default_width(c: Column) -> f32 {
    match c {
        Column::Name => 320.0,
        Column::Modified | Column::Created => 150.0,
        Column::Type => 160.0,
        Column::Size => 100.0,
        Column::Attributes => 90.0,
        Column::Status => 64.0,
        Column::Folder => 260.0,
        Column::Match => 360.0,
        Column::Git => 44.0,
    }
}

pub(super) fn label(c: Column) -> &'static str {
    match c {
        Column::Name => t("Name"),
        Column::Modified => t("Date modified"),
        Column::Type => t("Type"),
        Column::Size => t("Size"),
        Column::Created => t("Date created"),
        Column::Attributes => t("Attributes"),
        Column::Status => t("Status"),
        Column::Folder => t("Folder"),
        Column::Match => t("Match"),
        Column::Git => t("Git"),
    }
}

fn sort_key(c: Column) -> Option<SortKey> {
    match c {
        Column::Name => Some(SortKey::Name),
        Column::Modified => Some(SortKey::Modified),
        Column::Type => Some(SortKey::Type),
        Column::Size => Some(SortKey::Size),
        Column::Created => Some(SortKey::Created),
        Column::Attributes | Column::Status | Column::Folder | Column::Match | Column::Git => None,
    }
}

/// Draws the sticky header at the top of the visible area and handles its interaction.
pub(super) fn header(list: &mut FileList, ui: &mut Ui, frame: &Frame, env: &mut Env) {
    let p = env.palette;
    let top = frame.clip.min.y - m::LIST_HEADER_HEIGHT;
    let bar = Rect::from_x_y_ranges(frame.clip.x_range(), top..=frame.clip.min.y);
    let painter = ui.painter().with_clip_rect(bar);
    painter.rect_filled(bar, 0, p.content);
    painter.hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, p.divider));
    let left = frame.origin.x + m::LIST_MARGIN;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let id = ui.scope_id().with("list_header");

    // Free space right of the columns: the column menu.
    let used = left + list.header.total_width();
    if used < bar.right() {
        let rest = Rect::from_x_y_ranges(used..=bar.right(), bar.y_range());
        ui.interact(rest, id.with("rest"), Sense::click()).context_menu(|ui| column_menu(ui, env));
    }

    let cols = list.header.cols.clone();
    let mut reorder = None;
    for &(c, x, w) in &cols {
        let rect = Rect::from_min_size(pos2(left + x, top), vec2(w, m::LIST_HEADER_HEIGHT));
        let resp = ui.interact(rect.intersect(bar), id.with(c.id()), Sense::click_and_drag());
        let dragging = list.header.drag.is_some_and(|(d, _)| d == c);
        let fill = if dragging || resp.is_pointer_button_down_on() {
            Some(mix(p.content, p.text, 0.10))
        } else if resp.hovered() {
            Some(mix(p.content, p.text, 0.05))
        } else {
            None
        };
        if let Some(fill) = fill {
            painter.rect_filled(rect.shrink2(vec2(1.0, 2.0)), m::RADIUS_CONTROL, fill);
        }
        let text_pos = pos2(rect.left() + m::CELL_PAD, rect.center().y);
        let text_clip = painter.with_clip_rect(rect.shrink2(vec2(2.0, 0.0)).intersect(bar));
        text_clip.text(text_pos, Align2::LEFT_CENTER, label(c), font.clone(), p.text_secondary);
        let key = sort_key(c);
        if key.is_some_and(|k| k == env.settings.sort.key) {
            sort_arrow(&painter, pos2(rect.center().x, rect.top() + 6.0), env.settings.sort.descending, p);
        }
        painter.vline(rect.right() - 0.5, (rect.top() + 7.0)..=(rect.bottom() - 7.0), Stroke::new(1.0, p.divider));

        if resp.clicked()
            && let Some(key) = key
        {
            env.settings.sort = env.settings.sort.clicked(key);
            env.settings_changed = true;
        }
        if resp.drag_started() {
            let grab = resp.interact_pointer_pos().map_or(0.0, |pos| pos.x - rect.left());
            list.header.drag = Some((c, grab));
        }
        if dragging && resp.drag_stopped() {
            reorder = Some(c);
        }
        resp.context_menu(|ui| column_menu(ui, env));
    }

    // Border grips after the cells, so they win the pointer.
    for &(c, x, w) in &cols {
        let edge = left + x + w;
        let grip = Rect::from_x_y_ranges((edge - m::COLUMN_GRIP)..=(edge + m::COLUMN_GRIP), bar.y_range());
        let resp = ui.interact(grip.intersect(bar), id.with(("grip", c.id())), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
        }
        if resp.dragged() {
            let width = (w + resp.drag_delta().x).max(m::COLUMN_MIN_WIDTH);
            env.settings.column_widths.insert(c.id().to_owned(), width);
        }
        if resp.drag_stopped() {
            env.settings_changed = true;
        }
    }

    if let Some((c, grab)) = list.header.drag {
        let pointer = ui.ctx().pointer_latest_pos().unwrap_or_default().x;
        let slot = cols.iter().take_while(|&&(_, x, w)| left + x + w / 2.0 < pointer).count();
        let marker = cols.get(slot).map_or(left + list.header.total_width(), |&(_, x, _)| left + x);
        painter.vline(marker, bar.y_range(), Stroke::new(2.0, p.accent));
        let w = cols.iter().find(|e| e.0 == c).map_or(100.0, |e| e.2);
        let ghost = Rect::from_min_size(pos2(pointer - grab, top + 2.0), vec2(w, m::LIST_HEADER_HEIGHT - 4.0));
        painter.rect_filled(ghost, m::RADIUS_CONTROL, p.popup.gamma_multiply(0.92));
        painter.rect_stroke(ghost, m::RADIUS_CONTROL, Stroke::new(1.0, p.divider), egui::StrokeKind::Inside);
        let pos = pos2(ghost.left() + m::CELL_PAD, ghost.center().y);
        painter.text(pos, Align2::LEFT_CENTER, label(c), font, p.text);
        if let Some(c) = reorder {
            move_column(env.settings, &cols, c, slot);
            env.settings_changed = true;
            list.header.drag = None;
        } else if !ui.input(|i| i.pointer.any_down()) {
            list.header.drag = None;
        }
    }
}

/// Moves column `c` before the shown column at `slot` (or to the end).
fn move_column(settings: &mut Settings, shown: &[(Column, f32, f32)], c: Column, slot: usize) {
    let from = shown.iter().position(|e| e.0 == c).unwrap_or(0);
    let target = if slot > from { slot - 1 } else { slot };
    let before = shown.iter().map(|e| e.0).filter(|&x| x != c).nth(target);
    settings.columns.retain(|&x| x != c);
    match before.and_then(|b| settings.columns.iter().position(|&x| x == b)) {
        Some(pos) => settings.columns.insert(pos, c),
        None => settings.columns.push(c),
    }
}

/// Explorer-style sort indicator: a small chevron at the top center of the header cell.
fn sort_arrow(painter: &egui::Painter, center: egui::Pos2, descending: bool, p: &crate::theme::Palette) {
    let dy = if descending { 2.0 } else { -2.0 };
    let stroke = Stroke::new(1.2, p.text_tertiary);
    painter.line_segment([center + vec2(-4.0, -dy), center + vec2(0.0, dy)], stroke);
    painter.line_segment([center + vec2(0.0, dy), center + vec2(4.0, -dy)], stroke);
}

fn column_menu(ui: &mut Ui, env: &mut Env) {
    for c in Column::ALL {
        let mut on = env.settings.columns.contains(&c);
        let text = match c {
            Column::Status => t("Status (cloud folders)"),
            Column::Git => t("Git (repositories)"),
            _ => label(c),
        };
        if ui.add_enabled(c != Column::Name, Checkbox::new(&mut on, text)).changed() {
            if on {
                env.settings.columns.push(c);
            } else {
                env.settings.columns.retain(|&x| x != c);
            }
            env.settings_changed = true;
        }
    }
}
