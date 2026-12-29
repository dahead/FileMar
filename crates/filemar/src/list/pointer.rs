//! Mouse handling of the list body: hover, click / Ctrl+click / Shift+click selection (on press, like Explorer),
//! double-click opens, right-click selects, middle click opens a folder in a new tab, the rubber band from empty
//! space and from a row beside its icon and name (Ctrl adds to the selection) scrolling automatically when the
//! pointer leaves the list, dragging the selection (past a small threshold) and Ctrl+wheel zoom. The canvas forwards GPUI's mouse events here; the pointer's
//! state is `filemar_view::pointer`.

use super::{FileList, ListEvent};
use crate::list::view_states::ViewStates;
use filemar_core::zoom::ZoomChange;
use filemar_fs::listing::{Row, SelectMode};
use filemar_ui_base::geom::V2;
use filemar_view::pointer::DRAG_THRESHOLD;
use filemar_view::rows::{Band, Click, GroupAction, GroupHit};
use filemar_view::view_cx::ViewEvent;
use gpui::{Context, Modifiers, MouseButton, MouseDownEvent, Window};
use std::time::Instant;

impl FileList {
    fn row_at(&self, views: &ViewStates, p: V2) -> Option<Row> {
        self.read_view(views, |v, vcx| v.row_at(vcx, p))
    }

    /// A press of the list body at `p` (window coordinates of `e`).
    pub(super) fn mouse_down(
        &mut self,
        views: &mut ViewStates,
        e: &MouseDownEvent,
        p: V2,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (button, mods, clicks) = (e.button, e.modifiers, e.click_count);
        self.core.pointer_mut().pos = p;
        self.press_ends_rename(window, cx);
        let command = mods.control || mods.platform;
        let mode = if command { SelectMode::Add } else { SelectMode::Replace };
        match button {
            MouseButton::Left => {
                if self.header_down(views, p, Click::of(clicks), cx) || self.core.viewport_mut().scroll_mut().press(p) {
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
                if let Some(hit) = self.core.group_hit(p) {
                    self.group_action(hit);
                    cx.notify();
                    return;
                }
                let hovered = self.row_at(views, p);
                self.core.pointer_mut().hovered = hovered;
                if clicks == 2 && !mods.shift && !command && !mods.alt {
                    if let Some(row) = hovered {
                        let item = self.core.shown().view()[row];
                        self.core.select().only(item);
                        *self.core.pointer_mut() = Default::default();
                        self.open_selected(views, cx);
                    }
                    return;
                }
                // A row holds its item at its grip only (details: icon and name): a press beside it draws the band,
                // which takes the row with it. Shift extends the selection anywhere on the row.
                let held = hovered
                    .filter(|&row| mods.shift || self.core.pointer().grips.holds(self.core.shown().view()[row], p.x));
                match held {
                    Some(row) => {
                        let item = self.core.shown().view()[row];
                        self.core.pointer_mut().pressed = Some(row);
                        self.core.pointer_mut().drag_armed = true;
                        self.core.pointer_mut().press_pos = Some(p);
                        if mods.shift {
                            self.core.select().range(row, mode);
                        } else if command {
                            self.core.select().toggle(item);
                        } else if self.core.sel().is_selected(item) {
                            self.core.pointer_mut().pending_single = Some(self.core.content().named_ref(item));
                            self.core.select().set_cursor(Some(item));
                            self.core.select().set_anchor(Some(item));
                        } else {
                            self.core.select().only(item);
                        }
                    }
                    None => {
                        self.core.select().begin_band(mode);
                        let start = self.core.viewport().to_content(p);
                        self.core.pointer_mut().band = Some(Band::new(start));
                        self.core.pointer_mut().band_tick = Some(Instant::now());
                        if let Some(row) = hovered {
                            let item = self.core.shown().view()[row];
                            self.core.update_band(p);
                            self.core.select().set_cursor(Some(item));
                            self.core.select().set_anchor(Some(item));
                        }
                    }
                }
            }
            MouseButton::Right => {
                if self.header_menu(views, p, cx) {
                    return;
                }
                if !self.core.viewport().body().contains(p) {
                    return;
                }
                match self.row_at(views, p).map(|row| self.core.shown().view()[row]) {
                    Some(item) if !self.core.sel().is_selected(item) => self.core.select().only(item),
                    Some(item) => self.core.select().set_cursor(Some(item)),
                    None if !command => self.core.select().clear(),
                    None => {}
                }
                cx.emit(ListEvent::View(ViewEvent::ContextMenu(p.to_point())));
            }
            MouseButton::Middle => {
                if let Some(row) = self.row_at(views, p) {
                    let item = self.core.shown().view()[row];
                    if self.core.listing().item(item).is_dir()
                        && let Some(place) = self.info().item_place(&self.core, item)
                    {
                        cx.emit(ListEvent::View(ViewEvent::OpenInNewTab(place)));
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn mouse_move(
        &mut self,
        views: &mut ViewStates,
        p: V2,
        left_down: bool,
        mods: Modifiers,
        cx: &mut Context<Self>,
    ) {
        self.core.pointer_mut().pos = p;
        if left_down {
            if self.core.viewport_mut().scroll_mut().drag_to(p) || self.header_drag(views, p, cx) {
                cx.notify();
                return;
            }
            if self.core.pointer().band.is_some() {
                self.core.update_band(p);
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
        let hovered = self.row_at(views, p);
        let group = self.core.group_hit(p);
        if group != self.core.pointer().group {
            self.core.pointer_mut().group = group;
            cx.notify();
        }
        if hovered != self.core.pointer().hovered
            || self.header_shown(views).is_some_and(|h| h.menu_at(p))
            || self.core.viewport().scroll().on_bar(p)
        {
            self.core.pointer_mut().hovered = hovered;
            cx.notify();
        } else if self.core.pointer().tip.is_some() {
            // The tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    pub(super) fn mouse_up(&mut self, views: &mut ViewStates, p: V2, cx: &mut Context<Self>) {
        self.core.pointer_mut().pos = p;
        self.core.pointer_mut().drag_armed = false;
        if self.core.viewport_mut().scroll_mut().release() || self.header_up(views, p, cx) {
            cx.notify();
            return;
        }
        if let Some(mut pending) = self.core.pointer_mut().pending_single.take()
            && let Some(item) = self.core.resolve_named(&mut pending)
        {
            self.core.select().only(item);
        }
        self.core.pointer_mut().pressed = None;
        self.core.pointer_mut().press_pos = None;
        if self.core.pointer_mut().band.take().is_some() {
            self.core.select().end_band();
        }
        cx.notify();
    }

    /// The pointer left the list (hover ends).
    pub(super) fn mouse_exit(&mut self, cx: &mut Context<Self>) {
        let hovered = self.core.pointer_mut().hovered.take().is_some();
        if self.core.pointer_mut().group.take().is_some() || hovered {
            cx.notify();
        }
    }

    /// A click on an action of a group's head.
    fn group_action(&mut self, hit: GroupHit) {
        match hit.action {
            GroupAction::InvertSelection => {
                let n = self.core.shown().view().len();
                let rows = self.core.viewport().layout().groups().rows(hit.group, n);
                self.core.select().invert_rows(rows);
            }
            GroupAction::ToggleCollapsed => {
                let view = self.core.shown().view();
                let rows = self.core.viewport().layout().groups().rows(hit.group, view.len());
                let sel = self.core.sel();
                let selected = rows.items(view).iter().copied().filter(|&item| sel.is_selected(item)).collect();
                let stamp = self.core.content().index_stamp();
                // A head collapsed while pinned stays in view: it keeps its place in the content, above the rows.
                let head = self.core.viewport().layout().group_head(hit.group, view.len());
                self.core.viewport_mut().reveal(head);
                let returning = self.grouping.toggle_collapsed(hit.group, selected, stamp);
                // The head under the pointer is found again in the next paint's layout.
                self.core.pointer_mut().group = None;
                self.rebuild_view();
                if let Some(items) = returning {
                    let rows = self.grouping.starts().rows(hit.group, self.core.shown().view().len());
                    self.core.select().add_among(rows, &items);
                }
            }
        }
    }

    /// Mouse wheel over the list: scrolls (Shift: sideways; the list view scrolls sideways anyway), Ctrl zooms one
    /// step per notch.
    pub(super) fn wheel(
        &mut self,
        views: &mut ViewStates,
        delta: V2,
        notches: f32,
        mods: Modifiers,
        cx: &mut Context<Self>,
    ) {
        if mods.control || mods.platform {
            for step in self.core.pointer_mut().zoom_wheel.turned(notches) {
                self.zoom(views, ZoomChange::Step(step), cx);
            }
            return;
        }
        self.core.pointer_mut().zoom_wheel.clear();
        let sideways = mods.shift || matches!(self.core.viewport().layout(), filemar_view::layout::Layout::List { .. });
        let delta = if sideways && delta.x == 0.0 { V2 { x: delta.y, y: 0.0 } } else { delta };
        if self.core.viewport_mut().scroll_mut().by(delta) {
            let p = self.core.pointer().pos;
            self.core.pointer_mut().hovered = self.row_at(views, p);
            cx.notify();
        }
    }
}
