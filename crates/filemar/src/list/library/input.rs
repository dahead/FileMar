//! Mouse and keyboard in the library. A click selects a volume or a plate (Ctrl toggles, Shift the volumes from
//! the last clicked one on its shelf), a drag from a selected one drags the selection, a double click opens a file
//! or browses into a folder (a plate, a box, the end piece's shelf), a middle click opens a folder in a new tab, a
//! click on the free wall lets the selection go. A right click opens the context menu of the piece (selected first)
//! or of the shown folder. The wheel scrolls the bookcase. The arrows move along the volumes (←/→, past a board's
//! end onto the next) and from board to board (↑/↓, the volume nearest across); Shift extends, Ctrl moves only the
//! keyboard, Ctrl+Space toggles; Page Up/Down move a page of boards, Home/End to the first and last piece.
//! Type-ahead finds a volume by name on any shelf read.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use super::Library;
use super::{Hit, Spot};
use crate::keys::Key;
use crate::list::view_cx::{ListRequest, ViewMut, ViewRead};
use crate::theme::library as ts;
use gpui::{
    Context, DispatchPhase, Hitbox, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
};
use std::path::PathBuf;

/// The left button held down: on the free wall without Ctrl, a click lets the selection go; on a selected piece
/// without Ctrl or Shift, a click that does not drag selects that piece alone.
#[derive(Clone)]
pub(super) struct Press {
    clears: bool,
    /// A press on a selected volume: it alone is selected on release if the pointer stayed and it still shows the
    /// same path (the shelves may change meanwhile).
    single: Option<(Spot, V2, PathBuf)>,
}

impl Library {
    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        vcx.core.viewport_mut().set_keyboard_focus(false);
        vcx.request(ListRequest::EndTypeAhead);
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let spot = self.spot(p).filter(|&s| s != Spot::Plate(0) || e.button != MouseButton::Left);
        match (e.button, spot) {
            (MouseButton::Left, Some(s)) if e.click_count == 2 && !command && !mods.shift => self.open(vcx, s),
            (MouseButton::Left, _) if e.click_count == 2 => {}
            (MouseButton::Left, Some(Spot::More(_))) => {}
            (MouseButton::Left, Some(s)) => {
                // A selected piece keeps the selection for a drag; a click without one selects it alone.
                let keep = self.selected(&vcx.read(), s) && !command && !mods.shift;
                if keep {
                    self.picks.set_cursor(Some(s));
                } else {
                    self.select(vcx, s, command, mods.shift);
                }
                vcx.core.pointer_mut().drag_armed = self.selected(&vcx.read(), s);
                let single = keep.then(|| self.path(&vcx.read(), s)).flatten().map(|(path, _)| (s, p, path));
                self.drops.set_press(Some(Press { clears: false, single }));
            }
            (MouseButton::Left, None) => {
                self.drops.set_press(Some(Press { clears: !command && !mods.shift, single: None }));
            }
            (MouseButton::Middle, Some(s)) => self.open_in_new_tab(vcx, s, cx),
            (MouseButton::Right, Some(s)) if s != Spot::Plate(0) && !matches!(s, Spot::More(_)) => {
                if !self.selected(&vcx.read(), s) {
                    self.select(vcx, s, false, false);
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, _) => {
                if !command {
                    self.clear_selection(vcx);
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, cx: &mut Context<FileList>) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if self.drops.pressing() && e.pressed_button != Some(MouseButton::Left) {
            self.drops.set_press(None);
        }
        let hovered = if over { self.spot(p) } else { None };
        if hovered != self.hover.hovered() || hovered.is_some() {
            // Something new lights up, or the tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, p: V2, cx: &mut Context<FileList>) {
        vcx.core.pointer_mut().drag_armed = false;
        let Some(press) = self.drops.take_press() else { return };
        if press.clears {
            self.clear_selection(vcx);
            cx.notify();
        }
        if let Some((spot, at, path)) = press.single
            && ((p.x - at.x).powi(2) + (p.y - at.y).powi(2)).sqrt() < super::super::pointer::DRAG_THRESHOLD
            && self.path(&vcx.read(), spot).is_some_and(|(now, _)| now == path)
        {
            self.select(vcx, spot, false, false);
            cx.notify();
        }
    }

    fn wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<FileList>) {
        let dy = match e.delta {
            ScrollDelta::Lines(d) => d.y * ts::WHEEL_STEP,
            ScrollDelta::Pixels(d) => f32::from(d.y),
        };
        self.map.scroll_by(-(dy));
        cx.notify();
    }

    /// Keys of the library; returns whether the key was used.
    pub(in crate::list) fn key_pressed(
        &mut self,
        vcx: &mut ViewMut<'_>,
        ks: &Keystroke,
        cx: &mut Context<FileList>,
    ) -> bool {
        let mods = ks.modifiers;
        let command = mods.control || mods.platform;
        if mods.alt {
            return false;
        }
        if Key::of(ks) == Some(Key::Space) && command {
            if let Some(c) = self.picks.cursor() {
                self.select(vcx, c, true, false);
                vcx.core.viewport_mut().set_keyboard_focus(true);
                cx.notify();
            }
            return true;
        }
        let count = self.board_count();
        if count == 0 {
            return false;
        }
        let page = ((self.map.area().height() / ts::SHELF_H).floor() as i64).max(1);
        let target = match Key::of(ks) {
            Some(Key::ArrowLeft) => self.step(&vcx.read(), -1),
            Some(Key::ArrowRight) => self.step(&vcx.read(), 1),
            Some(Key::ArrowUp) => self.across(&vcx.read(), -1),
            Some(Key::ArrowDown) => self.across(&vcx.read(), 1),
            Some(Key::PageUp) => self.across(&vcx.read(), -page),
            Some(Key::PageDown) => self.across(&vcx.read(), page),
            Some(Key::Home) => self.first_piece(&vcx.read(), 0, true),
            Some(Key::End) => self.first_piece(&vcx.read(), count - 1, false),
            _ => return false,
        };
        let Some(target) = target else { return true };
        if command && !mods.shift {
            self.picks.set_cursor(Some(target));
        } else if target != Spot::Plate(0) && !matches!(target, Spot::More(_)) {
            self.select(vcx, target, false, mods.shift);
        } else {
            self.picks.set_cursor(Some(target));
        }
        self.reveal = true;
        vcx.core.viewport_mut().set_keyboard_focus(true);
        cx.notify();
        true
    }

    /// The pieces of the keyboard's board, and where the keyboard is among them.
    fn cursor_board(&self, vcx: &ViewRead<'_>) -> (u32, Vec<Hit>, Option<usize>) {
        let cursor = self.picks.cursor().unwrap_or(Spot::Plate(0));
        let b = self.board_of(cursor).min(self.board_count().saturating_sub(1));
        let mut pieces = Vec::new();
        self.pieces(vcx, b, &mut pieces);
        let at = pieces.iter().position(|h| h.spot == cursor);
        (b, pieces, at)
    }

    /// The piece `by` places along the shelves from the keyboard's (onto the next or previous board past an end).
    fn step(&self, vcx: &ViewRead<'_>, by: i32) -> Option<Spot> {
        let (b, pieces, at) = self.cursor_board(vcx);
        let Some(at) = at else { return pieces.first().map(|h| h.spot) };
        match at as i64 + i64::from(by) {
            i if i < 0 => b.checked_sub(1).and_then(|b| self.first_piece(vcx, b, false)),
            i if i as usize >= pieces.len() => self.first_piece(vcx, b + 1, true),
            i => Some(pieces[i as usize].spot),
        }
    }

    /// The piece on the board `by` boards away nearest across from the keyboard's.
    fn across(&self, vcx: &ViewRead<'_>, by: i64) -> Option<Spot> {
        let (b, pieces, at) = self.cursor_board(vcx);
        let x = at.map_or(f32::MIN, |a| pieces[a].rect.center().x);
        let last = i64::from(self.board_count()) - 1;
        let to = (i64::from(b) + by).clamp(0, last) as u32;
        let mut there = Vec::new();
        self.pieces(vcx, to, &mut there);
        let near = there.iter().min_by(|a, c| (a.rect.center().x - x).abs().total_cmp(&(c.rect.center().x - x).abs()));
        near.map(|h| h.spot)
    }

    /// The first (or last) piece of board `b`.
    fn first_piece(&self, vcx: &ViewRead<'_>, b: u32, first: bool) -> Option<Spot> {
        if b >= self.board_count() {
            return None;
        }
        let mut pieces = Vec::new();
        self.pieces(vcx, b, &mut pieces);
        // The shown folder's own plate stands for nothing to select.
        let mut pieces = pieces.iter().map(|h| h.spot).filter(|&s| s != Spot::Plate(0));
        if first { pieces.next() } else { pieces.next_back() }
    }

    /// Type-ahead: selects the next volume (after the keyboard's, or from it with `skip_current` false) whose name
    /// starts with `prefix` (lowercase), on the first shelf or a subfolder's shelf that is read.
    pub(in crate::list) fn type_ahead_to(
        &mut self,
        vcx: &mut ViewMut<'_>,
        prefix: &str,
        skip_current: bool,
        cx: &mut Context<FileList>,
    ) {
        let Some(sh) = self.shelved(&vcx.read()) else { return };
        let (files, dirs) = (sh.files.len() as u32, sh.dirs.len() as u32);
        let mut spots: Vec<Spot> = Vec::new();
        spots.extend((0..files).map(|k| Spot::Book(0, k)));
        for s in 1..=dirs {
            spots.push(Spot::Plate(s));
            let b = self.board_of(Spot::Plate(s));
            let mut pieces = Vec::new();
            self.pieces(&vcx.read(), b, &mut pieces);
            spots.extend(pieces.iter().filter(|h| matches!(h.spot, Spot::Book(..))).map(|h| h.spot));
        }
        if spots.is_empty() {
            return;
        }
        let start = self
            .picks
            .cursor()
            .and_then(|c| spots.iter().position(|&s| s == c))
            .map_or(0, |i| i + skip_current as usize);
        let n = spots.len();
        let found = (0..n)
            .map(|k| spots[(start + k) % n])
            .find(|&s| self.lower(&vcx.read(), s).is_some_and(|n| n.starts_with(prefix)));
        if let Some(spot) = found {
            self.select(vcx, spot, false, false);
            self.reveal = true;
            vcx.core.viewport_mut().set_keyboard_focus(true);
            cx.notify();
        }
    }
}

/// The window-level mouse listeners of a library frame.
pub(super) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| {
            if l.press_ends_rename(Some(V2::from_point(e.position)), window, cx) {
                l.with_views(cx, |v, vcx, cx| v.library.mouse_down(vcx, e, cx));
            }
        });
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let over = hb.is_hovered(window);
            let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.library.mouse_move(vcx, e, over, cx)));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let p = V2::from_point(e.position);
            let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.library.mouse_up(vcx, p, cx)));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |l, cx| l.with_views(cx, |v, _, cx| v.library.wheel(e, cx)));
        cx.stop_propagation();
    });
}
