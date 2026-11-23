//! Mouse handling of the list body: hover, click / Ctrl+click / Shift+click selection (on press, like Explorer),
//! double-click opens, right-click selects, middle click opens a folder in a new tab, the rubber band from empty
//! space (Ctrl adds to the selection) scrolling automatically when the pointer leaves the list, dragging the
//! selection (past a small threshold) and Ctrl+wheel zoom. The canvas forwards GPUI's mouse events here.

use super::geom::{Rect, V2};
use super::{FileList, ListEvent};
use crate::theme::metrics as m;
use gpui::{Context, Modifiers, MouseButton, Window};
use std::time::Instant;

/// Pointer movement after pressing on an item before it becomes a drag of the selection.
pub(in crate::list) const DRAG_THRESHOLD: f32 = 6.0;

#[derive(Default)]
pub(super) struct PointerState {
    /// Pointer position in window coordinates (last event).
    pub pos: V2,
    /// Row under the pointer.
    pub hovered: Option<usize>,
    /// Row the primary button went down on (pressed look until release).
    pub pressed: Option<usize>,
    /// The primary button went down on an item and is still down: a GPUI drag now drags the selection.
    pub drag_armed: bool,
    /// Where the primary button went down on an item (drag threshold).
    press_pos: Option<V2>,
    /// Press on an already selected item without modifiers: on release without dragging, only this item stays
    /// selected (a drag moves the whole selection).
    pending_single: Option<u32>,
    pub band: Option<Band>,
    rows: Vec<u32>,
    /// Time of the last autoscroll step of the band.
    band_tick: Option<Instant>,
    /// The hovered item's name is shortened: its rectangle (window coordinates) and the item, for the tooltip.
    pub tip: Option<(Rect, u32)>,
    /// Ctrl+wheel movement not yet turned into a zoom step (touchpads send small deltas).
    zoom_rest: f32,
}

impl PointerState {
    /// A reload replaced the items: a pending press follows its item (`find` maps an old item number to the new
    /// one), the name tooltip goes (it is found again while painting).
    pub fn items_replaced(&mut self, find: impl Fn(u32) -> Option<u32>) {
        self.pending_single = self.pending_single.and_then(find);
        self.tip = None;
    }
}

pub(super) struct Band {
    /// Content coordinates, so the band stays anchored while the list scrolls.
    start: V2,
    current: V2,
    toggle: bool,
}

impl Band {
    pub fn rect(&self) -> Rect {
        Rect::from_two_pos(self.start, self.current)
    }
}

impl FileList {
    fn to_content(&self, p: V2) -> V2 {
        p - self.origin
    }

    fn row_at(&self, p: V2) -> Option<usize> {
        if self.is_landscape() {
            return self.scape_row_at(p);
        }
        if self.is_timeline() {
            return self.timeline_row_at(p);
        }
        if self.is_fps() || self.is_plat() || self.is_space() || self.is_calendar() || self.is_library() {
            return None;
        }
        if self.is_metro() {
            return self.metro_board_row_at(p);
        }
        if !self.body.contains(p) || self.scroll.on_bar(p) {
            return None;
        }
        self.layout.hit(self.to_content(p), self.view.len())
    }

    pub(super) fn mouse_down(
        &mut self,
        button: MouseButton,
        p: V2,
        mods: Modifiers,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.pointer.pos = p;
        if self.rename.is_some() {
            if self.rename_rect().is_some_and(|r| r.contains(p)) {
                return; // the field handles its own clicks
            }
            // Clicking elsewhere ends the rename.
            self.finish_rename(true, window, cx);
        }
        let command = mods.control || mods.platform;
        match button {
            MouseButton::Left => {
                if self.header_down(p, clicks, cx) || self.scroll.press(p) {
                    cx.notify();
                    return;
                }
                if !self.body.contains(p) {
                    return;
                }
                self.keyboard_focus = false;
                self.type_ahead.reset();
                // A plain click lets the books selected below the folder (in the library) go.
                if !command && !mods.shift {
                    self.deep_clear();
                }
                let hovered = self.row_at(p);
                self.pointer.hovered = hovered;
                if clicks == 2 && !mods.shift && !command && !mods.alt {
                    if let Some(row) = hovered {
                        self.sel.select_only(self.view[row]);
                        self.pointer = Default::default();
                        self.open_selected(cx);
                    }
                    return;
                }
                match hovered {
                    Some(row) => {
                        let item = self.view[row];
                        self.pointer.pressed = Some(row);
                        self.pointer.drag_armed = true;
                        self.pointer.press_pos = Some(p);
                        if mods.shift {
                            self.sel.select_range(&self.view, row, command);
                        } else if command {
                            self.sel.toggle(item);
                        } else if self.sel.is_selected(item) {
                            self.pointer.pending_single = Some(item);
                            self.sel.cursor = Some(item);
                            self.sel.anchor = Some(item);
                        } else {
                            self.sel.select_only(item);
                        }
                    }
                    None => {
                        self.sel.begin_band(command);
                        let start = self.to_content(p);
                        self.pointer.band = Some(Band { start, current: start, toggle: command });
                        self.pointer.band_tick = Some(Instant::now());
                    }
                }
            }
            MouseButton::Right => {
                if self.header_menu(p, cx) {
                    return;
                }
                if !self.body.contains(p) {
                    return;
                }
                match self.row_at(p) {
                    Some(row) if !self.sel.is_selected(self.view[row]) => self.sel.select_only(self.view[row]),
                    Some(row) => self.sel.cursor = Some(self.view[row]),
                    None if !command => self.sel.clear(),
                    None => {}
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            MouseButton::Middle => {
                if let Some(row) = self.row_at(p) {
                    let item = self.view[row] as usize;
                    if self.listing.item(item).is_dir() {
                        cx.emit(ListEvent::OpenInNewTab(self.item_path(item)));
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn mouse_move(&mut self, p: V2, left_down: bool, mods: Modifiers, cx: &mut Context<Self>) {
        self.pointer.pos = p;
        if left_down {
            if self.scroll.drag_to(p) || self.header_drag(p, cx) {
                cx.notify();
                return;
            }
            if self.pointer.band.is_some() {
                self.update_band(p);
                cx.notify();
                return;
            }
            if let (Some(_), Some(from)) = (self.pointer.pressed, self.pointer.press_pos)
                && ((p.x - from.x).powi(2) + (p.y - from.y).powi(2)).sqrt() >= DRAG_THRESHOLD
                && !mods.shift
            {
                self.pointer.pending_single = None;
                self.pointer.pressed = None;
                self.pointer.press_pos = None;
                cx.notify();
            }
            return;
        }
        let hovered = self.row_at(p);
        if hovered != self.pointer.hovered || self.header.bar.contains(p) || self.scroll.on_bar(p) {
            self.pointer.hovered = hovered;
            cx.notify();
        } else if self.pointer.tip.is_some() {
            // The tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    pub(super) fn mouse_up(&mut self, p: V2, cx: &mut Context<Self>) {
        self.pointer.pos = p;
        self.pointer.drag_armed = false;
        if self.scroll.release() || self.header_up(p, cx) {
            cx.notify();
            return;
        }
        if let Some(item) = self.pointer.pending_single.take() {
            self.sel.select_only(item);
        }
        self.pointer.pressed = None;
        self.pointer.press_pos = None;
        if self.pointer.band.take().is_some() {
            self.sel.end_band();
        }
        cx.notify();
    }

    /// The pointer left the list (hover ends).
    pub(super) fn mouse_exit(&mut self, cx: &mut Context<Self>) {
        if self.pointer.hovered.take().is_some() {
            cx.notify();
        }
    }

    /// Mouse wheel over the list: scrolls (Shift: sideways; the list view scrolls sideways anyway), Ctrl zooms one
    /// step per notch.
    pub(super) fn wheel(&mut self, delta: V2, lines: f32, mods: Modifiers, cx: &mut Context<Self>) {
        if mods.control || mods.platform {
            self.pointer.zoom_rest += lines;
            if self.pointer.zoom_rest.abs() >= 1.0 {
                let larger = self.pointer.zoom_rest > 0.0;
                self.pointer.zoom_rest -= self.pointer.zoom_rest.signum();
                self.zoom(larger, cx);
            }
            return;
        }
        self.pointer.zoom_rest = 0.0;
        let sideways = mods.shift || matches!(self.layout, super::layout::Layout::List { .. });
        let delta = if sideways && delta.x == 0.0 { V2 { x: delta.y, y: 0.0 } } else { delta };
        if self.scroll.by(delta) {
            let p = self.pointer.pos;
            self.pointer.hovered = self.row_at(p);
            cx.notify();
        }
    }

    /// The band follows the pointer `p` (window coordinates); the selection becomes the band start state plus the
    /// items inside.
    fn update_band(&mut self, p: V2) {
        // Keep the band inside the content (the pointer may be far outside the window).
        let content = self.to_content(p);
        let size = self.layout.content_size(self.view.len(), self.scroll.viewport());
        let current = V2 { x: content.x.clamp(0.0, size.x), y: content.y.clamp(0.0, size.y) };
        let Some(band) = &mut self.pointer.band else { return };
        band.current = current;
        let (rect, toggle) = (band.rect(), band.toggle);
        let mut rows = std::mem::take(&mut self.pointer.rows);
        rows.clear();
        self.layout.rows_in(rect, self.view.len(), |row| rows.push(self.view[row]));
        self.sel.apply_band(rows.iter().copied(), toggle);
        self.pointer.rows = rows;
    }

    /// Scrolls while the band's pointer is outside the body, faster the farther out it is; returns whether it
    /// scrolled (the canvas asks for another frame then).
    pub(super) fn band_autoscroll(&mut self) -> bool {
        if self.pointer.band.is_none() {
            return false;
        }
        let now = Instant::now();
        let dt = self.pointer.band_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.pointer.band_tick = Some(now);
        let (p, clip) = (self.pointer.pos, self.body);
        let edge = |outside: f32| (outside / 48.0).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
        let mut delta = V2::ZERO;
        if p.y < clip.top() {
            delta.y = edge(clip.top() - p.y);
        } else if p.y > clip.bottom() {
            delta.y = -edge(p.y - clip.bottom());
        }
        if p.x < clip.left() {
            delta.x = edge(clip.left() - p.x);
        } else if p.x > clip.right() {
            delta.x = -edge(p.x - clip.right());
        }
        let outside = delta != V2::ZERO || !clip.contains(p);
        if delta != V2::ZERO {
            let before = self.scroll.offset;
            self.scroll.by(delta);
            self.origin = self.origin - (self.scroll.offset - before);
            self.update_band(p);
        }
        outside
    }
}
