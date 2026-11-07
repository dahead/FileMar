//! Mouse handling of the list: hover, click / Ctrl+click / Shift+click selection (on press, like Explorer),
//! double-click opens, right-click selects, and the rubber band from empty space (Ctrl adds to the selection),
//! scrolling automatically when the pointer leaves the list while dragging it.

use super::show::Frame;
use super::{Env, FileList};
use crate::theme::{Palette, metrics as m};
use egui::{Pos2, Rect, Response, Stroke, StrokeKind, Ui, Vec2, vec2};

#[derive(Default)]
pub(super) struct PointerState {
    /// Row under the pointer.
    pub hovered: Option<usize>,
    /// Row the primary button went down on (pressed look until release).
    pub pressed: Option<usize>,
    /// Press on an already selected item without modifiers: on release without dragging, only this item stays
    /// selected (a drag moves the whole selection).
    pending_single: Option<u32>,
    pub band: Option<Band>,
    rows: Vec<u32>,
}

pub(super) struct Band {
    /// Content coordinates, so the band stays anchored while the list scrolls.
    start: Pos2,
    current: Pos2,
    toggle: bool,
}

impl Band {
    fn rect(&self) -> Rect {
        Rect::from_two_pos(self.start, self.current)
    }
}

pub(super) fn handle(list: &mut FileList, ui: &Ui, response: &Response, frame: &Frame, env: &mut Env) {
    let n = list.view.len();
    let to_content = |p: Pos2| p - frame.origin.to_vec2();
    let pointer = ui.ctx().pointer_latest_pos();
    // `hovered`, not `contains_pointer`: the latter is also true under widgets on top of the list, such as the
    // scroll bars, so pressing a scroll bar would start a rubber band as well.
    let in_body = pointer.filter(|p| frame.clip.contains(*p) && response.hovered());
    list.pointer.hovered = in_body.and_then(|p| frame.layout.hit(to_content(p), n));
    let (pressed, secondary, released, down, mods) = ui.input(|i| {
        let pr = &i.pointer;
        (pr.primary_pressed(), pr.secondary_pressed(), pr.primary_released(), pr.primary_down(), i.modifiers)
    });

    if pressed && let Some(p) = in_body {
        list.keyboard_focus = false;
        list.type_ahead.reset();
        match list.pointer.hovered {
            Some(row) => {
                let item = list.view[row];
                list.pointer.pressed = Some(row);
                if mods.shift {
                    list.sel.select_range(&list.view, row, mods.command);
                } else if mods.command {
                    list.sel.toggle(item);
                } else if list.sel.is_selected(item) {
                    list.pointer.pending_single = Some(item);
                    list.sel.cursor = Some(item);
                    list.sel.anchor = Some(item);
                } else {
                    list.sel.select_only(item);
                }
            }
            None => {
                list.sel.begin_band(mods.command);
                let start = to_content(p);
                list.pointer.band = Some(Band { start, current: start, toggle: mods.command });
            }
        }
    }
    if secondary && in_body.is_some() {
        match list.pointer.hovered {
            Some(row) if !list.sel.is_selected(list.view[row]) => list.sel.select_only(list.view[row]),
            Some(_) => {}
            None if !mods.command => list.sel.clear(),
            None => {}
        }
    }
    let middle = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle));
    if middle && let Some(row) = list.pointer.hovered {
        let item = list.view[row] as usize;
        if list.listing.item(item).is_dir() {
            let path = list.item_path(item);
            list.requests.push(super::ListRequest::OpenInNewTab(path));
        }
    }
    if response.double_clicked()
        && !mods.any()
        && let Some(row) = list.pointer.hovered
    {
        list.sel.select_only(list.view[row]);
        list.open_selected(env.settings);
        return;
    }

    if response.drag_started_by(egui::PointerButton::Primary)
        && list.pointer.pressed.is_some()
        && list.pointer.band.is_none()
        && !mods.shift
    {
        list.pointer.pending_single = None;
        list.pointer.pressed = None;
        list.start_drag(ui.ctx());
    }
    if list.pointer.band.is_some() && down {
        update_band(list, ui, frame, pointer);
    }
    if released || !down {
        if let Some(item) = list.pointer.pending_single.take()
            && !response.drag_stopped()
        {
            list.sel.select_only(item);
        }
        list.pointer.pressed = None;
        if list.pointer.band.take().is_some() {
            list.sel.end_band();
        }
    }
}

fn update_band(list: &mut FileList, ui: &Ui, frame: &Frame, pointer: Option<Pos2>) {
    let Some(p) = pointer else { return };
    // Scroll while the pointer is outside the visible area, faster the farther out it is.
    let dt = ui.input(|i| i.stable_dt).min(0.05);
    let edge = |outside: f32| (outside / 48.0).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
    let mut scroll = Vec2::ZERO;
    if p.y < frame.clip.top() {
        scroll.y = edge(frame.clip.top() - p.y);
    } else if p.y > frame.clip.bottom() {
        scroll.y = -edge(p.y - frame.clip.bottom());
    }
    if p.x < frame.clip.left() {
        scroll.x = edge(frame.clip.left() - p.x);
    } else if p.x > frame.clip.right() {
        scroll.x = -edge(p.x - frame.clip.right());
    }
    if scroll != Vec2::ZERO {
        ui.scroll_with_delta(scroll);
        ui.ctx().request_repaint();
    }
    // Keep the band inside the content (the pointer may be far outside the window).
    let content = p - frame.origin.to_vec2();
    let size = frame.layout.content_size(list.view.len(), frame.viewport.size());
    let current = content.clamp(Pos2::ZERO, size.to_pos2());
    let Some(band) = &mut list.pointer.band else { return };
    band.current = current;
    let (rect, toggle) = (band.rect(), band.toggle);
    let mut rows = std::mem::take(&mut list.pointer.rows);
    rows.clear();
    frame.layout.rows_in(rect, list.view.len(), |row| rows.push(list.view[row]));
    list.sel.apply_band(rows.iter().copied(), toggle);
    list.pointer.rows = rows;
}

pub(super) fn paint_band(list: &FileList, ui: &Ui, frame: &Frame, p: &Palette) {
    let Some(band) = &list.pointer.band else { return };
    let rect = frame.screen_rect(band.rect());
    if rect.width() < 1.0 && rect.height() < 1.0 {
        return;
    }
    let painter = ui.painter().with_clip_rect(frame.clip);
    painter.rect_filled(rect, 0, p.accent.gamma_multiply(0.15));
    painter.rect_stroke(rect.expand2(vec2(0.0, 0.0)), 0, Stroke::new(1.0, p.accent), StrokeKind::Inside);
}
