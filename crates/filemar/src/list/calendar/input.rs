//! Mouse and keyboard in the calendar. A click on a day selects it and lists its files (Shift: the days from the
//! last clicked one), on a week's column head that week, on a month's label that month. In the day list a click
//! selects a row (Ctrl toggles, Shift the rows from the last clicked one), a drag from it drags the selection, a
//! double click opens the file or (on the folder line) browses to its folder, a middle click opens that folder in a
//! new tab; a click on the free ground lets the rows' selection go. A right click opens the context menu of the row
//! (selected first) or of the shown folder. The wheel scrolls the years or the list under the pointer. The arrows
//! move the keyboard's day (↑/↓ a day, ←/→ a week; Shift extends), Page Up/Down a month, Home/End the first and
//! last day with files; the list follows it.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use super::Calendar;
use super::Spot;
use crate::keys::Key;
use crate::list::view_cx::{ListRequest, ViewMut};
use crate::theme::calendar as ts;
use filemar_scenes::calendar::{self, Day};
use gpui::{
    Context, DispatchPhase, Hitbox, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

/// The left button held down: on the free ground without Ctrl, a click lets the rows' selection go.
#[derive(Clone, Copy)]
pub(super) struct Press {
    clears: bool,
}

impl Calendar {
    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        vcx.core.viewport_mut().set_keyboard_focus(false);
        vcx.request(ListRequest::EndTypeAhead);
        self.sync_items(vcx);
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let spot = self.spot(p);
        match (e.button, spot) {
            (MouseButton::Left, Some(Spot::Row(k))) if e.click_count == 2 && !command && !mods.shift => {
                self.open_row(vcx, k);
            }
            (MouseButton::Left, Some(Spot::Folder(k))) if e.click_count == 2 && !command && !mods.shift => {
                self.open_folder(vcx, k, false, cx);
            }
            (MouseButton::Left, _) if e.click_count == 2 => {}
            (MouseButton::Left, Some(Spot::Row(k) | Spot::Folder(k))) => {
                self.select_row(vcx, k, command, mods.shift);
                vcx.core.pointer_mut().drag_armed = self.row_selected(&vcx.read(), k);
                self.press = Some(Press { clears: false });
            }
            (MouseButton::Left, Some(s)) => {
                if let Some((from, to)) = Self::spot_days(s) {
                    self.pick_days(vcx, from, to, mods.shift);
                }
            }
            (MouseButton::Left, None) => self.press = Some(Press { clears: !command }),
            (MouseButton::Middle, Some(Spot::Row(k) | Spot::Folder(k))) => self.open_folder(vcx, k, true, cx),
            (MouseButton::Right, Some(Spot::Row(k) | Spot::Folder(k))) => {
                if !self.row_selected(&vcx.read(), k) {
                    self.select_row(vcx, k, false, false);
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, _) => {
                self.clear_selection(vcx);
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    /// Selects the days `from..=to` (`extend`: together with the days from the last clicked one) and puts the
    /// keyboard's day on the first.
    fn pick_days(&mut self, vcx: &mut ViewMut<'_>, from: Day, to: Day, extend: bool) {
        match self.day_picks.anchor().copied().filter(|_| extend) {
            Some(anchor) => self.set_range(vcx, anchor.min(from), anchor.max(to)),
            None => {
                self.day_picks.set_anchor(Some(from));
                self.set_range(vcx, from, to);
            }
        }
        self.day_picks.set_cursor(Some(from));
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if self.press.is_some() && e.pressed_button != Some(MouseButton::Left) {
            self.press = None;
        }
        let hovered = if over { self.spot(p) } else { None };
        if hovered != self.hover.hovered() || hovered.is_some() {
            // Something new lights up, or the tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        vcx.core.pointer_mut().drag_armed = false;
        if self.press.take().is_some_and(|p| p.clears) {
            self.clear_selection(vcx);
            cx.notify();
        }
    }

    fn wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        // The user's lines per wheel notch, as rows of the list; the years move by a fixed step per notch.
        let rows = crate::shared::Shared::get(cx).settings().scroll_lines as f32;
        let (list_dy, years_dy) = match e.delta {
            ScrollDelta::Lines(d) => (d.y / LINES_PER_NOTCH * rows * ts::LIST_ROW, d.y * ts::WHEEL_STEP),
            ScrollDelta::Pixels(d) => (f32::from(d.y), f32::from(d.y)),
        };
        if !self.rows.wheel(p, list_dy) {
            self.years.scroll_by(-years_dy);
        }
        cx.notify();
    }

    /// Keys of the calendar; returns whether the key was used.
    pub(in crate::list) fn key_pressed(
        &mut self,
        vcx: &mut ViewMut<'_>,
        ks: &Keystroke,
        cx: &mut Context<FileList>,
    ) -> bool {
        let Some(table) = self.slot.model().cloned() else { return false };
        let mods = ks.modifiers;
        if mods.alt || mods.control || mods.platform {
            return false;
        }
        let counts = table.counts(self.kind);
        let Some((first, last)) = counts.bounds() else { return false };
        let cur = self.day_picks.cursor().or(self.days.range().map(|r| r.1)).unwrap_or(last);
        let next = match Key::of(ks) {
            Some(Key::ArrowUp) => cur - 1,
            Some(Key::ArrowDown) => cur + 1,
            Some(Key::ArrowLeft) => cur - 7,
            Some(Key::ArrowRight) => cur + 7,
            Some(Key::PageUp) => calendar::add_months(cur, -1),
            Some(Key::PageDown) => calendar::add_months(cur, 1),
            Some(Key::Home) => first,
            Some(Key::End) => last,
            Some(Key::Escape) => {
                if self.drop_picks() {
                    cx.notify();
                }
                return false;
            }
            _ => return false,
        };
        let years = counts.years();
        let next = shown_day(years, cur, next);
        match self.day_picks.anchor().copied().filter(|_| mods.shift) {
            Some(anchor) => self.set_range(vcx, anchor, next),
            None => {
                self.day_picks.set_anchor(Some(next));
                self.set_range(vcx, next, next);
            }
        }
        self.day_picks.set_cursor(Some(next));
        self.years.reveal(years, next);
        vcx.core.viewport_mut().set_keyboard_focus(true);
        cx.notify();
        true
    }
}

/// `to` where its year is shown (holds days with files), else the nearest shown year's day in the direction moved:
/// the last day of an earlier year, the first day of a later one; `from` where there is none.
fn shown_day(years: &[i32], from: Day, to: Day) -> Day {
    let year = calendar::day_year(to);
    if years.contains(&year) {
        return to;
    }
    let near = if to < from {
        years.iter().copied().filter(|&y| y < year).max().map(|y| calendar::year_span(y).1)
    } else {
        years.iter().copied().filter(|&y| y > year).min().map(|y| calendar::year_span(y).0)
    };
    near.unwrap_or(from)
}

/// The window-level mouse listeners of a calendar frame.
pub(super) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| {
            l.press_ends_rename(None, window, cx);
            l.with_views(cx, |v, vcx, cx| v.calendar.mouse_down(vcx, e, cx));
        });
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let over = hb.is_hovered(window);
            let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.calendar.mouse_move(vcx, e, over, cx)));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.calendar.mouse_up(vcx, cx)));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |l, cx| l.with_views(cx, |v, _, cx| v.calendar.wheel(e, cx)));
        cx.stop_propagation();
    });
}
