//! The mouse on the metro map: a click on a station selects it (Ctrl toggles, Shift adds), a click on a "+n"
//! unfolds its station, a click on the free ground lets the selection go; the wheel scrolls (Shift+wheel sideways,
//! Ctrl+wheel zooms around the pointer), dragging pans the map, a double click on a station goes to its folder, a
//! middle click opens it in a new tab, a right click opens the context menu of the station (selected first) or of
//! the shown folder. What happens over the departures board and its divider goes to the board first.

use super::board::{BoardMove, BoardRelease};
use super::{Metro, node_path};
use crate::theme as tm;
use filemar_fs::listing::SelectGesture;
use filemar_ui_base::geom::V2;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::{App, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollWheelEvent, Window};

/// The left button held down on the map.
#[derive(Clone, Copy)]
pub(super) struct Press {
    last: V2,
    /// Pointer travel since the press (pixels).
    moved: f32,
    /// Pressed on the free ground without Ctrl: a click there lets the selection go.
    clears: bool,
}

impl Metro {
    fn map_press(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent) {
        self.board.focus = false;
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        vcx.core.viewport_mut().set_keyboard_focus(false);
        vcx.request(ListRequest::EndTypeAhead);
        self.stations.sync(&self.plan, self.slot.get(), vcx.core);
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        if e.button == MouseButton::Left
            && let Some(s) = self.geo().count_at(self.counts.hits(), p)
        {
            if let Some(node) = self.plan.map().stations[s as usize].node {
                self.plan.unfold(node);
            }
            return vcx.notify();
        }
        let station = self.geo().station_at(p);
        let place = station
            .and_then(|s| self.plan.map().stations[s as usize].node)
            .and_then(|node| node_path(&self.slot, node))
            .and_then(|path| vcx.place_at(&path));
        match (e.button, station) {
            (MouseButton::Left, _) if e.click_count == 2 => {
                if let Some(place) = place.filter(|_| !command && !mods.shift) {
                    vcx.request(ListRequest::Navigate { place, reselect: None });
                }
            }
            (MouseButton::Left, _) => {
                if let Some(s) = station {
                    let gesture = match (command, mods.shift) {
                        (true, _) => SelectGesture::Toggle,
                        (false, true) => SelectGesture::Add,
                        (false, false) => SelectGesture::Only,
                    };
                    self.stations.select(&self.plan, &mut self.picks, vcx, s, gesture);
                }
                let clears = station.is_none() && !command;
                self.drops.set_press(Some(Press { last: p, moved: 0.0, clears }));
            }
            (MouseButton::Middle, _) => {
                if let Some(place) = place {
                    vcx.emit(ViewEvent::OpenInNewTab(place));
                }
            }
            (MouseButton::Right, Some(s)) => {
                if !self.stations.selected(&self.plan, vcx.core, s) {
                    self.stations.select(&self.plan, &mut self.picks, vcx, s, SelectGesture::Only);
                }
                self.picks.set_cursor(self.plan.map().stations[s as usize].node);
                vcx.emit(ViewEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, None) => {
                self.stations.clear_selection(vcx);
                vcx.emit(ViewEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        vcx.notify();
    }

    fn map_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if self.drops.press().is_none() {
            let hovered = if over { self.geo().station_at(p) } else { None };
            if hovered != self.hover.hovered() {
                self.hover.set_hovered(hovered);
                vcx.notify();
            } else if hovered.is_some() {
                // The tooltip waits for the pointer to rest.
                vcx.notify();
            }
            return;
        }
        if e.pressed_button != Some(MouseButton::Left) {
            self.drops.set_press(None);
            return;
        }
        let bounds = self.geo().bounds();
        let Some(press) = self.drops.press_mut() else { return };
        let d = p - press.last;
        press.last = p;
        press.moved += d.x.abs() + d.y.abs();
        if press.moved >= tm::DRAG_THRESHOLD {
            self.camera.pan_by(self.counts.area(), bounds, d);
            vcx.notify();
        }
    }
}

/// The board (the list's own rows) is asked first, then the map.
impl ViewMouse for Metro {
    fn press_to(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut App) -> PressTo {
        let to = self.board.press(vcx, e);
        if matches!(to, Some(PressTo::Rows)) {
            self.stations.clear_picked();
            self.hover.set_hovered(None);
        }
        to.unwrap_or(PressTo::View)
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut Window, _: &mut App) {
        self.map_press(vcx, e);
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, cx: &mut App) -> Option<RowsMove> {
        match self.board.mouse_move(vcx, e, over, &mut self.hover, cx) {
            BoardMove::Kept => return None,
            BoardMove::Rows(rows) => return Some(rows),
            BoardMove::Map => {}
        }
        self.map_move(vcx, e, over);
        None
    }

    /// The left button went up: on the board the list's rows may get it; on the map a click on the free ground
    /// lets the selection go.
    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, cx: &mut App) -> bool {
        if e.button != MouseButton::Left {
            return false;
        }
        match self.board.release(vcx, cx) {
            BoardRelease::Kept => return false,
            BoardRelease::Rows => return true,
            BoardRelease::Map => {}
        }
        if let Some(press) = self.drops.take_press()
            && press.clears
            && press.moved < tm::DRAG_THRESHOLD
        {
            self.stations.clear_selection(vcx);
            vcx.notify();
        }
        false
    }

    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollWheelEvent, _: &mut App) -> bool {
        if let Some(rows) = self.board.wheel(e) {
            return rows;
        }
        let bounds = self.geo().bounds();
        if self.camera.wheel(self.counts.area(), bounds, e) {
            vcx.notify();
        }
        false
    }
}
