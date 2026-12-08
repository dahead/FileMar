//! Mouse and keyboard in the calendar. A click on a day selects it and lists its files (Shift: the days from the
//! last clicked one), on a week's column head that week, on a month's label that month. In the day list a click
//! selects a row (Ctrl toggles, Shift the rows from the last clicked one), a drag from it drags the selection, a
//! double click opens the file or (on the folder line) browses to its folder, a middle click opens that folder in a
//! new tab; a click on the free ground lets the rows' selection go. A right click opens the context menu of the row
//! (selected first) or of the shown folder. The wheel scrolls the years or the list under the pointer. The arrows
//! move the keyboard's day (↑/↓ a day, ←/→ a week; Shift extends), Page Up/Down a month, Home/End the first and
//! last day with files; the list follows it.

use super::Calendar;
use super::Spot;
use crate::model::{Day, DayRange, WEEKDAYS, Year};
use crate::theme as ts;
use filemar_core::keys::Key;
use filemar_ui_base::geom::V2;
use filemar_ui_base::keys::Pressed;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_mouse::{RowsMove, ViewMouse};
use gpui::{
    App, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollWheelEvent, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

/// The left button held down: on the free ground without Ctrl, a click lets the rows' selection go.
#[derive(Clone, Copy)]
pub(super) struct Press {
    clears: bool,
}

impl Calendar {
    /// Selects `days` (`extend`: together with the days from the last clicked one) and puts the keyboard's day on
    /// the first.
    fn pick_days(&mut self, vcx: &mut ViewMut<'_>, days: DayRange, extend: bool) {
        match self.day_picks.anchor().copied().filter(|_| extend) {
            Some(anchor) => self.set_range(vcx, days.with(anchor)),
            None => {
                self.day_picks.set_anchor(Some(days.first()));
                self.set_range(vcx, days);
            }
        }
        self.day_picks.set_cursor(Some(days.first()));
    }

    /// Keys of the calendar; returns whether the key was used.
    pub(crate) fn key_pressed(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke) -> bool {
        let Some(table) = self.slot.model().cloned() else { return false };
        let mods = ks.modifiers;
        if mods.alt || mods.control || mods.platform {
            return false;
        }
        let counts = table.counts(self.kind);
        let Some(bounds) = counts.bounds() else { return false };
        let cur = self.day_picks.cursor().or(self.days.range().map(DayRange::last)).unwrap_or(bounds.last());
        let next = match Key::of(ks) {
            Some(Key::ArrowUp) => cur.plus(-1),
            Some(Key::ArrowDown) => cur.plus(1),
            Some(Key::ArrowLeft) => cur.plus(-(WEEKDAYS as i32)),
            Some(Key::ArrowRight) => cur.plus(WEEKDAYS as i32),
            Some(Key::PageUp) => cur.plus_months(-1),
            Some(Key::PageDown) => cur.plus_months(1),
            Some(Key::Home) => bounds.first(),
            Some(Key::End) => bounds.last(),
            Some(Key::Escape) => {
                if self.drop_picks() {
                    vcx.notify();
                }
                return false;
            }
            _ => return false,
        };
        let years = counts.years();
        let next = shown_day(years, cur, next);
        match self.day_picks.anchor().copied().filter(|_| mods.shift) {
            Some(anchor) => self.set_range(vcx, DayRange::new(anchor, next)),
            None => {
                self.day_picks.set_anchor(Some(next));
                self.set_range(vcx, DayRange::single(next));
            }
        }
        self.day_picks.set_cursor(Some(next));
        self.years.reveal(years, next);
        vcx.core.viewport_mut().set_keyboard_focus(true);
        vcx.notify();
        true
    }
}

impl ViewMouse for Calendar {
    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut Window, _: &mut App) {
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
                self.open_folder(vcx, k, false);
            }
            (MouseButton::Left, _) if e.click_count == 2 => {}
            (MouseButton::Left, Some(Spot::Row(k) | Spot::Folder(k))) => {
                self.select_row(vcx, k, command, mods.shift);
                vcx.core.pointer_mut().drag_armed = self.row_selected(&vcx.read(), k);
                self.press = Some(Press { clears: false });
            }
            (MouseButton::Left, Some(s)) => {
                if let Some(days) = Self::spot_days(s) {
                    self.pick_days(vcx, days, mods.shift);
                }
            }
            (MouseButton::Left, None) => self.press = Some(Press { clears: !command }),
            (MouseButton::Middle, Some(Spot::Row(k) | Spot::Folder(k))) => self.open_folder(vcx, k, true),
            (MouseButton::Right, Some(Spot::Row(k) | Spot::Folder(k))) => {
                if !self.row_selected(&vcx.read(), k) {
                    self.select_row(vcx, k, false, false);
                }
                vcx.emit(ViewEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, _) => {
                self.clear_selection(vcx);
                vcx.emit(ViewEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        vcx.notify();
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if self.press.is_some() && e.pressed_button != Some(MouseButton::Left) {
            self.press = None;
        }
        let hovered = if over { self.spot(p) } else { None };
        if hovered != self.hover.hovered() || hovered.is_some() {
            // Something new lights up, or the tooltip waits for the pointer to rest.
            vcx.notify();
        }
        None
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        if e.button != MouseButton::Left {
            return false;
        }
        vcx.core.pointer_mut().drag_armed = false;
        if self.press.take().is_some_and(|p| p.clears) {
            self.clear_selection(vcx);
            vcx.notify();
        }
        false
    }

    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollWheelEvent, cx: &mut App) -> bool {
        let p = V2::from_point(e.position);
        // The user's lines per wheel notch, as rows of the list; the years move by a fixed step per notch.
        let rows = vcx.host().settings(cx).list.scroll_lines.get() as f32;
        let (list_dy, years_dy) = match e.delta {
            ScrollDelta::Lines(d) => (d.y / LINES_PER_NOTCH * rows * ts::LIST_ROW, d.y * ts::WHEEL_STEP),
            ScrollDelta::Pixels(d) => (f32::from(d.y), f32::from(d.y)),
        };
        if !self.rows.wheel(p, list_dy) {
            self.years.scroll_by(-years_dy);
        }
        vcx.notify();
        false
    }
}

/// `to` where its year is shown (holds days with files), else the nearest shown year's day in the direction moved:
/// the last day of an earlier year, the first day of a later one; `from` where there is none.
fn shown_day(years: &[Year], from: Day, to: Day) -> Day {
    let year = to.year();
    if years.contains(&year) {
        return to;
    }
    let near = if to < from {
        years.iter().copied().filter(|&y| y < year).max().map(|y| y.days().last())
    } else {
        years.iter().copied().filter(|&y| y > year).min().map(|y| y.days().first())
    };
    near.unwrap_or(from)
}
