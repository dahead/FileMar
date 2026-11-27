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
        p - self.core.origin
    }

    fn row_at(&self, p: V2) -> Option<usize> {
        super::view::view_of(self.core.mode()).row_at(self, p)
    }

    /// The row of the list's grid under window point `p`, not on the scroll bar.
    pub(super) fn grid_row_at(&self, p: V2) -> Option<usize> {
        if !self.core.body.contains(p) || self.core.scroll.on_bar(p) {
            return None;
        }
        self.grid_hit(p)
    }

    /// The row of the list's grid at window point `p`.
    pub(super) fn grid_hit(&self, p: V2) -> Option<usize> {
        self.core.layout.hit(self.to_content(p), self.core.view.len())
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
        window.focus(&self.core.focus, cx);
        self.core.pointer.pos = p;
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
                if self.header_down(p, clicks, cx) || self.core.scroll.press(p) {
                    cx.notify();
                    return;
                }
                if !self.core.body.contains(p) {
                    return;
                }
                self.core.keyboard_focus = false;
                self.type_ahead.reset();
                // A plain click lets the books selected below the folder (in the library) go.
                if !command && !mods.shift {
                    self.deep_clear();
                }
                let hovered = self.row_at(p);
                self.core.pointer.hovered = hovered;
                if clicks == 2 && !mods.shift && !command && !mods.alt {
                    if let Some(row) = hovered {
                        self.core.sel.select_only(self.core.view[row]);
                        self.core.pointer = Default::default();
                        self.open_selected(cx);
                    }
                    return;
                }
                match hovered {
                    Some(row) => {
                        let item = self.core.view[row];
                        self.core.pointer.pressed = Some(row);
                        self.core.pointer.drag_armed = true;
                        self.core.pointer.press_pos = Some(p);
                        if mods.shift {
                            self.core.sel.select_range(&self.core.view, row, command);
                        } else if command {
                            self.core.sel.toggle(item);
                        } else if self.core.sel.is_selected(item) {
                            self.core.pointer.pending_single = Some(item);
                            self.core.sel.cursor = Some(item);
                            self.core.sel.anchor = Some(item);
                        } else {
                            self.core.sel.select_only(item);
                        }
                    }
                    None => {
                        self.core.sel.begin_band(command);
                        let start = self.to_content(p);
                        self.core.pointer.band = Some(Band { start, current: start, toggle: command });
                        self.core.pointer.band_tick = Some(Instant::now());
                    }
                }
            }
            MouseButton::Right => {
                if self.header_menu(p, cx) {
                    return;
                }
                if !self.core.body.contains(p) {
                    return;
                }
                match self.row_at(p) {
                    Some(row) if !self.core.sel.is_selected(self.core.view[row]) => {
                        self.core.sel.select_only(self.core.view[row])
                    }
                    Some(row) => self.core.sel.cursor = Some(self.core.view[row]),
                    None if !command => self.core.sel.clear(),
                    None => {}
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            MouseButton::Middle => {
                if let Some(row) = self.row_at(p) {
                    let item = self.core.view[row] as usize;
                    if self.core.listing.item(item).is_dir() {
                        cx.emit(ListEvent::OpenInNewTab(self.item_path(item)));
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn mouse_move(&mut self, p: V2, left_down: bool, mods: Modifiers, cx: &mut Context<Self>) {
        self.core.pointer.pos = p;
        if left_down {
            if self.core.scroll.drag_to(p) || self.header_drag(p, cx) {
                cx.notify();
                return;
            }
            if self.core.pointer.band.is_some() {
                self.update_band(p);
                cx.notify();
                return;
            }
            if let (Some(_), Some(from)) = (self.core.pointer.pressed, self.core.pointer.press_pos)
                && ((p.x - from.x).powi(2) + (p.y - from.y).powi(2)).sqrt() >= DRAG_THRESHOLD
                && !mods.shift
            {
                self.core.pointer.pending_single = None;
                self.core.pointer.pressed = None;
                self.core.pointer.press_pos = None;
                cx.notify();
            }
            return;
        }
        let hovered = self.row_at(p);
        if hovered != self.core.pointer.hovered
            || self.views.classic.header.bar.contains(p)
            || self.core.scroll.on_bar(p)
        {
            self.core.pointer.hovered = hovered;
            cx.notify();
        } else if self.core.pointer.tip.is_some() {
            // The tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    pub(super) fn mouse_up(&mut self, p: V2, cx: &mut Context<Self>) {
        self.core.pointer.pos = p;
        self.core.pointer.drag_armed = false;
        if self.core.scroll.release() || self.header_up(p, cx) {
            cx.notify();
            return;
        }
        if let Some(item) = self.core.pointer.pending_single.take() {
            self.core.sel.select_only(item);
        }
        self.core.pointer.pressed = None;
        self.core.pointer.press_pos = None;
        if self.core.pointer.band.take().is_some() {
            self.core.sel.end_band();
        }
        cx.notify();
    }

    /// The pointer left the list (hover ends).
    pub(super) fn mouse_exit(&mut self, cx: &mut Context<Self>) {
        if self.core.pointer.hovered.take().is_some() {
            cx.notify();
        }
    }

    /// Mouse wheel over the list: scrolls (Shift: sideways; the list view scrolls sideways anyway), Ctrl zooms one
    /// step per notch.
    pub(super) fn wheel(&mut self, delta: V2, lines: f32, mods: Modifiers, cx: &mut Context<Self>) {
        if mods.control || mods.platform {
            self.core.pointer.zoom_rest += lines;
            if self.core.pointer.zoom_rest.abs() >= 1.0 {
                let larger = self.core.pointer.zoom_rest > 0.0;
                self.core.pointer.zoom_rest -= self.core.pointer.zoom_rest.signum();
                self.zoom(larger, cx);
            }
            return;
        }
        self.core.pointer.zoom_rest = 0.0;
        let sideways = mods.shift || matches!(self.core.layout, super::layout::Layout::List { .. });
        let delta = if sideways && delta.x == 0.0 { V2 { x: delta.y, y: 0.0 } } else { delta };
        if self.core.scroll.by(delta) {
            let p = self.core.pointer.pos;
            self.core.pointer.hovered = self.row_at(p);
            cx.notify();
        }
    }

    /// The band follows the pointer `p` (window coordinates); the selection becomes the band start state plus the
    /// items inside.
    fn update_band(&mut self, p: V2) {
        // Keep the band inside the content (the pointer may be far outside the window).
        let content = self.to_content(p);
        let size = self.core.layout.content_size(self.core.view.len(), self.core.scroll.viewport());
        let current = V2 { x: content.x.clamp(0.0, size.x), y: content.y.clamp(0.0, size.y) };
        let Some(band) = &mut self.core.pointer.band else { return };
        band.current = current;
        let (rect, toggle) = (band.rect(), band.toggle);
        let mut rows = std::mem::take(&mut self.core.pointer.rows);
        rows.clear();
        self.core.layout.rows_in(rect, self.core.view.len(), |row| rows.push(self.core.view[row]));
        self.core.sel.apply_band(rows.iter().copied(), toggle);
        self.core.pointer.rows = rows;
    }

    /// Scrolls while the band's pointer is outside the body, faster the farther out it is; returns whether it
    /// scrolled (the canvas asks for another frame then).
    pub(super) fn band_autoscroll(&mut self) -> bool {
        if self.core.pointer.band.is_none() {
            return false;
        }
        let now = Instant::now();
        let dt = self.core.pointer.band_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.core.pointer.band_tick = Some(now);
        let (p, clip) = (self.core.pointer.pos, self.core.body);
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
            let before = self.core.scroll.offset;
            self.core.scroll.by(delta);
            self.core.origin = self.core.origin - (self.core.scroll.offset - before);
            self.update_band(p);
        }
        outside
    }
}
