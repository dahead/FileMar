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
use super::Spot;
use crate::theme::calendar as ts;
use filemar_core::calendar::days::{self, Day};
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

impl FileList {
    fn calendar_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.core.focus, cx);
        if self.rename.is_some() {
            self.finish_rename(true, window, cx);
        }
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        self.core.keyboard_focus = false;
        self.type_ahead.reset();
        self.calendar_sync_items();
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let spot = self.calendar_spot(p);
        match (e.button, spot) {
            (MouseButton::Left, Some(Spot::Row(k))) if e.click_count == 2 && !command && !mods.shift => {
                self.calendar_open_row(k, cx);
            }
            (MouseButton::Left, Some(Spot::Folder(k))) if e.click_count == 2 && !command && !mods.shift => {
                self.calendar_open_folder(k, false, cx);
            }
            (MouseButton::Left, _) if e.click_count == 2 => {}
            (MouseButton::Left, Some(Spot::Row(k) | Spot::Folder(k))) => {
                self.calendar_select_row(k, command, mods.shift);
                self.core.pointer.drag_armed = self.calendar_row_selected(k);
                self.views.calendar.press = Some(Press { clears: false });
            }
            (MouseButton::Left, Some(s)) => {
                if let Some((from, to)) = Self::calendar_spot_days(s) {
                    self.calendar_pick_days(from, to, mods.shift);
                }
            }
            (MouseButton::Left, None) => self.views.calendar.press = Some(Press { clears: !command }),
            (MouseButton::Middle, Some(Spot::Row(k) | Spot::Folder(k))) => self.calendar_open_folder(k, true, cx),
            (MouseButton::Right, Some(Spot::Row(k) | Spot::Folder(k))) => {
                if !self.calendar_row_selected(k) {
                    self.calendar_select_row(k, false, false);
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, _) => {
                self.calendar_clear_selection();
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    /// Selects the days `from..=to` (`extend`: together with the days from the last clicked one) and puts the
    /// keyboard's day on the first.
    fn calendar_pick_days(&mut self, from: Day, to: Day, extend: bool) {
        match self.views.calendar.anchor.filter(|_| extend) {
            Some(anchor) => self.calendar_set_range(anchor.min(from), anchor.max(to)),
            None => {
                self.views.calendar.anchor = Some(from);
                self.calendar_set_range(from, to);
            }
        }
        self.views.calendar.cursor = Some(from);
    }

    fn calendar_mouse_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        if self.views.calendar.press.is_some() && e.pressed_button != Some(MouseButton::Left) {
            self.views.calendar.press = None;
        }
        let hovered = if over { self.calendar_spot(p) } else { None };
        if hovered != self.views.calendar.hovered || hovered.is_some() {
            // Something new lights up, or the tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    fn calendar_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.core.pointer.drag_armed = false;
        if self.views.calendar.press.take().is_some_and(|p| p.clears) {
            self.calendar_clear_selection();
            cx.notify();
        }
    }

    fn calendar_wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        // The user's lines per wheel notch, as rows of the list; the years move by a fixed step per notch.
        let rows = crate::shared::Shared::get(cx).settings.scroll_lines as f32;
        let (list_dy, years_dy) = match e.delta {
            ScrollDelta::Lines(d) => (d.y / LINES_PER_NOTCH * rows * ts::LIST_ROW, d.y * ts::WHEEL_STEP),
            ScrollDelta::Pixels(d) => (f32::from(d.y), f32::from(d.y)),
        };
        if !self.calendar_list_wheel(p, list_dy) {
            self.views.calendar.scroll -= years_dy;
        }
        cx.notify();
    }

    /// Keys of the calendar; returns whether the key was used.
    pub(in crate::list) fn calendar_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(table) = self.views.calendar.table.clone() else { return false };
        let mods = ks.modifiers;
        if mods.alt || mods.control || mods.platform {
            return false;
        }
        let counts = table.counts(self.views.calendar.kind);
        let Some((first, last)) = counts.bounds() else { return false };
        let cur = self.views.calendar.cursor.or(self.views.calendar.range.map(|r| r.1)).unwrap_or(last);
        let next = match ks.key.as_str() {
            "up" => cur - 1,
            "down" => cur + 1,
            "left" => cur - 7,
            "right" => cur + 7,
            "pageup" => days::add_months(cur, -1),
            "pagedown" => days::add_months(cur, 1),
            "home" => first,
            "end" => last,
            "escape" => {
                if self.calendar_drop_picks() {
                    cx.notify();
                }
                return false;
            }
            _ => return false,
        };
        let years = counts.years();
        let next = shown_day(years, cur, next);
        match self.views.calendar.anchor.filter(|_| mods.shift) {
            Some(anchor) => self.calendar_set_range(anchor, next),
            None => {
                self.views.calendar.anchor = Some(next);
                self.calendar_set_range(next, next);
            }
        }
        self.views.calendar.cursor = Some(next);
        self.calendar_reveal(next);
        self.core.keyboard_focus = true;
        cx.notify();
        true
    }
}

/// `to` where its year is shown (holds days with files), else the nearest shown year's day in the direction moved:
/// the last day of an earlier year, the first day of a later one; `from` where there is none.
fn shown_day(years: &[i32], from: Day, to: Day) -> Day {
    let year = days::year(to);
    if years.contains(&year) {
        return to;
    }
    let near = if to < from {
        years.iter().copied().filter(|&y| y < year).max().map(|y| days::year_span(y).1)
    } else {
        years.iter().copied().filter(|&y| y > year).min().map(|y| days::year_span(y).0)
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
        let _ = list.update(cx, |l, cx| l.calendar_mouse_down(e, window, cx));
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let over = hb.is_hovered(window);
            let _ = list.update(cx, |l, cx| l.calendar_mouse_move(e, over, cx));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let _ = list.update(cx, |l, cx| l.calendar_mouse_up(cx));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |l, cx| l.calendar_wheel(e, cx));
        cx.stop_propagation();
    });
}
