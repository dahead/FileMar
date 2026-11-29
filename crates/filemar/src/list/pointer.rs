//! Mouse handling of the list body: hover, click / Ctrl+click / Shift+click selection (on press, like Explorer),
//! double-click opens, right-click selects, middle click opens a folder in a new tab, the rubber band from empty
//! space (Ctrl adds to the selection) scrolling automatically when the pointer leaves the list, dragging the
//! selection (past a small threshold) and Ctrl+wheel zoom. The canvas forwards GPUI's mouse events here.

use super::core::{ItemRef, NamedRef};
use super::geom::{Rect, V2};
use super::{FileList, ListEvent};
use crate::theme::metrics as m;
use filemar_fs::listing::ItemIx;
use gpui::{Context, Modifiers, MouseButton, Window};
use std::time::Instant;

/// Pointer movement after pressing on an item before it becomes a drag of the selection.
pub(in crate::list) const DRAG_THRESHOLD: f32 = 6.0;

#[derive(Default)]
pub(super) struct PointerState {
    /// Pointer position in window coordinates (last event).
    pub(crate) pos: V2,
    /// Row under the pointer.
    pub(crate) hovered: Option<usize>,
    /// Row the primary button went down on (pressed look until release).
    pub(crate) pressed: Option<usize>,
    /// The primary button went down on an item and is still down: a GPUI drag now drags the selection.
    pub(crate) drag_armed: bool,
    /// Where the primary button went down on an item (drag threshold).
    press_pos: Option<V2>,
    /// Press on an already selected item without modifiers: on release without dragging, only this item stays
    /// selected (a drag moves the whole selection). Kept with its stamp and name: a reload of the folder finds it
    /// again by name, other items shown in between (a search, another folder) let it go.
    pending_single: Option<NamedRef>,
    pub(crate) band: Option<Band>,
    rows: Vec<ItemIx>,
    /// Time of the last autoscroll step of the band.
    band_tick: Option<Instant>,
    /// The hovered item's name is shortened: its rectangle (window coordinates) and the item, for the tooltip
    /// (read in render, before the next paint sets it again: resolved, so other items shown by then show none).
    pub(crate) tip: Option<(Rect, ItemRef)>,
    /// Ctrl+wheel movement not yet turned into a zoom step (touchpads send small deltas).
    zoom_rest: f32,
}

pub(super) struct Band {
    /// Content coordinates, so the band stays anchored while the list scrolls.
    start: V2,
    current: V2,
    toggle: bool,
}

impl Band {
    pub(super) fn rect(&self) -> Rect {
        Rect::from_two_pos(self.start, self.current)
    }
}

impl FileList {
    fn row_at(&self, p: V2) -> Option<usize> {
        self.read_view(|v, vcx| v.row_at(vcx, p))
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
        window.focus(self.core.focus(), cx);
        self.core.pointer_mut().pos = p;
        if self.rename.is_open() {
            if self.rename_rect().is_some_and(|r| r.contains(p)) {
                return; // the field handles its own clicks
            }
            // Clicking elsewhere ends the rename.
            self.finish_rename(true, window, cx);
        }
        let command = mods.control || mods.platform;
        match button {
            MouseButton::Left => {
                if self.header_down(p, clicks, cx) || self.core.viewport_mut().scroll_mut().press(p) {
                    cx.notify();
                    return;
                }
                if !self.core.viewport().body().contains(p) {
                    return;
                }
                self.core.viewport_mut().set_keyboard_focus(false);
                self.interaction.type_ahead_mut().reset();
                // A plain click lets the books selected below the folder (in the library) go.
                if !command && !mods.shift {
                    self.deep_clear();
                }
                let hovered = self.row_at(p);
                self.core.pointer_mut().hovered = hovered;
                if clicks == 2 && !mods.shift && !command && !mods.alt {
                    if let Some(row) = hovered {
                        let item = self.core.shown().view()[row];
                        self.core.sel_mut().select_only(item);
                        *self.core.pointer_mut() = Default::default();
                        self.open_selected(cx);
                    }
                    return;
                }
                match hovered {
                    Some(row) => {
                        let item = self.core.shown().view()[row];
                        self.core.pointer_mut().pressed = Some(row);
                        self.core.pointer_mut().drag_armed = true;
                        self.core.pointer_mut().press_pos = Some(p);
                        if mods.shift {
                            let p = self.core.parts();
                            let (view, sel) = (p.shown.view(), p.sel);
                            sel.select_range(view, row, command);
                        } else if command {
                            self.core.sel_mut().toggle(item);
                        } else if self.core.sel().is_selected(item) {
                            self.core.pointer_mut().pending_single = Some(self.core.content().named_ref(item));
                            self.core.sel_mut().set_cursor(Some(item));
                            self.core.sel_mut().set_anchor(Some(item));
                        } else {
                            self.core.sel_mut().select_only(item);
                        }
                    }
                    None => {
                        self.core.sel_mut().begin_band(command);
                        let start = self.core.viewport().to_content(p);
                        self.core.pointer_mut().band = Some(Band { start, current: start, toggle: command });
                        self.core.pointer_mut().band_tick = Some(Instant::now());
                    }
                }
            }
            MouseButton::Right => {
                if self.header_menu(p, cx) {
                    return;
                }
                if !self.core.viewport().body().contains(p) {
                    return;
                }
                match self.row_at(p).map(|row| self.core.shown().view()[row]) {
                    Some(item) if !self.core.sel().is_selected(item) => self.core.sel_mut().select_only(item),
                    Some(item) => self.core.sel_mut().set_cursor(Some(item)),
                    None if !command => self.core.sel_mut().clear(),
                    None => {}
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            MouseButton::Middle => {
                if let Some(row) = self.row_at(p) {
                    let item = self.core.shown().view()[row];
                    if self.core.listing().item(item).is_dir() {
                        cx.emit(ListEvent::OpenInNewTab(self.item_path(item)));
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn mouse_move(&mut self, p: V2, left_down: bool, mods: Modifiers, cx: &mut Context<Self>) {
        self.core.pointer_mut().pos = p;
        if left_down {
            if self.core.viewport_mut().scroll_mut().drag_to(p) || self.header_drag(p, cx) {
                cx.notify();
                return;
            }
            if self.core.pointer().band.is_some() {
                self.update_band(p);
                cx.notify();
                return;
            }
            if let (Some(_), Some(from)) = (self.core.pointer().pressed, self.core.pointer().press_pos)
                && ((p.x - from.x).powi(2) + (p.y - from.y).powi(2)).sqrt() >= DRAG_THRESHOLD
                && !mods.shift
            {
                self.core.pointer_mut().pending_single = None;
                self.core.pointer_mut().pressed = None;
                self.core.pointer_mut().press_pos = None;
                cx.notify();
            }
            return;
        }
        let hovered = self.row_at(p);
        if hovered != self.core.pointer().hovered
            || self.views.classic.header.bar.contains(p)
            || self.core.viewport().scroll().on_bar(p)
        {
            self.core.pointer_mut().hovered = hovered;
            cx.notify();
        } else if self.core.pointer().tip.is_some() {
            // The tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    pub(super) fn mouse_up(&mut self, p: V2, cx: &mut Context<Self>) {
        self.core.pointer_mut().pos = p;
        self.core.pointer_mut().drag_armed = false;
        if self.core.viewport_mut().scroll_mut().release() || self.header_up(p, cx) {
            cx.notify();
            return;
        }
        if let Some(mut pending) = self.core.pointer_mut().pending_single.take()
            && let Some(item) = self.core.content_mut().resolve_named(&mut pending)
        {
            self.core.sel_mut().select_only(item);
        }
        self.core.pointer_mut().pressed = None;
        self.core.pointer_mut().press_pos = None;
        if self.core.pointer_mut().band.take().is_some() {
            self.core.sel_mut().end_band();
        }
        cx.notify();
    }

    /// The pointer left the list (hover ends).
    pub(super) fn mouse_exit(&mut self, cx: &mut Context<Self>) {
        if self.core.pointer_mut().hovered.take().is_some() {
            cx.notify();
        }
    }

    /// Mouse wheel over the list: scrolls (Shift: sideways; the list view scrolls sideways anyway), Ctrl zooms one
    /// step per notch.
    pub(super) fn wheel(&mut self, delta: V2, lines: f32, mods: Modifiers, cx: &mut Context<Self>) {
        if mods.control || mods.platform {
            self.core.pointer_mut().zoom_rest += lines;
            if self.core.pointer().zoom_rest.abs() >= 1.0 {
                let larger = self.core.pointer().zoom_rest > 0.0;
                self.core.pointer_mut().zoom_rest -= self.core.pointer().zoom_rest.signum();
                self.zoom(larger, cx);
            }
            return;
        }
        self.core.pointer_mut().zoom_rest = 0.0;
        let sideways = mods.shift || matches!(self.core.viewport().layout(), super::layout::Layout::List { .. });
        let delta = if sideways && delta.x == 0.0 { V2 { x: delta.y, y: 0.0 } } else { delta };
        if self.core.viewport_mut().scroll_mut().by(delta) {
            let p = self.core.pointer().pos;
            self.core.pointer_mut().hovered = self.row_at(p);
            cx.notify();
        }
    }

    /// The band follows the pointer `p` (window coordinates); the selection becomes the band start state plus the
    /// items inside.
    fn update_band(&mut self, p: V2) {
        // Keep the band inside the content (the pointer may be far outside the window).
        let content = self.core.viewport().to_content(p);
        let size = self
            .core
            .viewport()
            .layout()
            .content_size(self.core.shown().view().len(), self.core.viewport().scroll().viewport());
        let current = V2 { x: content.x.clamp(0.0, size.x), y: content.y.clamp(0.0, size.y) };
        let Some(band) = &mut self.core.pointer_mut().band else { return };
        band.current = current;
        let (rect, toggle) = (band.rect(), band.toggle);
        let mut rows = std::mem::take(&mut self.core.pointer_mut().rows);
        rows.clear();
        self.core
            .viewport()
            .layout()
            .rows_in(rect, self.core.shown().view().len(), |row| rows.push(self.core.shown().view()[row]));
        self.core.sel_mut().apply_band(rows.iter().copied(), toggle);
        self.core.pointer_mut().rows = rows;
    }

    /// Scrolls while the band's pointer is outside the body, faster the farther out it is; returns whether it
    /// scrolled (the canvas asks for another frame then).
    pub(super) fn band_autoscroll(&mut self) -> bool {
        if self.core.pointer().band.is_none() {
            return false;
        }
        let now = Instant::now();
        let dt = self.core.pointer().band_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.core.pointer_mut().band_tick = Some(now);
        let (p, clip) = (self.core.pointer().pos, self.core.viewport().body());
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
            let before = self.core.viewport().scroll().offset;
            self.core.viewport_mut().scroll_mut().by(delta);
            let origin = self.core.viewport().origin() - (self.core.viewport().scroll().offset - before);
            self.core.viewport_mut().set_origin(origin);
            self.update_band(p);
        }
        outside
    }
}
