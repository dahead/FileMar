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
use super::{Hit, Spot};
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

impl FileList {
    fn library_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.core.focus, cx);
        if self.rename.is_some() {
            if self.rename_rect().is_some_and(|r| r.contains(V2::from_point(e.position))) {
                return;
            }
            self.finish_rename(true, window, cx);
        }
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        self.core.keyboard_focus = false;
        self.type_ahead.reset();
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let spot = self.library_spot(p).filter(|&s| s != Spot::Plate(0) || e.button != MouseButton::Left);
        match (e.button, spot) {
            (MouseButton::Left, Some(s)) if e.click_count == 2 && !command && !mods.shift => self.library_open(s, cx),
            (MouseButton::Left, _) if e.click_count == 2 => {}
            (MouseButton::Left, Some(Spot::More(_))) => {}
            (MouseButton::Left, Some(s)) => {
                // A selected piece keeps the selection for a drag; a click without one selects it alone.
                let keep = self.library_selected(s) && !command && !mods.shift;
                if keep {
                    self.views.library.cursor = Some(s);
                } else {
                    self.library_select(s, command, mods.shift);
                }
                self.core.pointer.drag_armed = self.library_selected(s);
                let single = keep.then(|| self.library_path(s)).flatten().map(|(path, _)| (s, p, path));
                self.views.library.press = Some(Press { clears: false, single });
            }
            (MouseButton::Left, None) => {
                self.views.library.press = Some(Press { clears: !command && !mods.shift, single: None });
            }
            (MouseButton::Middle, Some(s)) => self.library_open_in_new_tab(s, cx),
            (MouseButton::Right, Some(s)) if s != Spot::Plate(0) && !matches!(s, Spot::More(_)) => {
                if !self.library_selected(s) {
                    self.library_select(s, false, false);
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, _) => {
                if !command {
                    self.library_clear_selection();
                }
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    fn library_mouse_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        if self.views.library.press.is_some() && e.pressed_button != Some(MouseButton::Left) {
            self.views.library.press = None;
        }
        let hovered = if over { self.library_spot(p) } else { None };
        if hovered != self.views.library.hovered || hovered.is_some() {
            // Something new lights up, or the tooltip waits for the pointer to rest.
            cx.notify();
        }
    }

    fn library_mouse_up(&mut self, p: V2, cx: &mut Context<Self>) {
        self.core.pointer.drag_armed = false;
        let Some(press) = self.views.library.press.take() else { return };
        if press.clears {
            self.library_clear_selection();
            cx.notify();
        }
        if let Some((spot, at, path)) = press.single
            && ((p.x - at.x).powi(2) + (p.y - at.y).powi(2)).sqrt() < super::super::pointer::DRAG_THRESHOLD
            && self.library_path(spot).is_some_and(|(now, _)| now == path)
        {
            self.library_select(spot, false, false);
            cx.notify();
        }
    }

    fn library_wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let dy = match e.delta {
            ScrollDelta::Lines(d) => d.y * ts::WHEEL_STEP,
            ScrollDelta::Pixels(d) => f32::from(d.y),
        };
        self.views.library.scroll -= dy;
        cx.notify();
    }

    /// Keys of the library; returns whether the key was used.
    pub(in crate::list) fn library_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let mods = ks.modifiers;
        let command = mods.control || mods.platform;
        if mods.alt {
            return false;
        }
        if ks.key == "space" && command {
            if let Some(c) = self.views.library.cursor {
                self.library_select(c, true, false);
                self.core.keyboard_focus = true;
                cx.notify();
            }
            return true;
        }
        let count = self.library_board_count();
        if count == 0 {
            return false;
        }
        let page = ((self.views.library.area.height() / ts::SHELF_H).floor() as i64).max(1);
        let target = match ks.key.as_str() {
            "left" => self.library_step(-1),
            "right" => self.library_step(1),
            "up" => self.library_across(-1),
            "down" => self.library_across(1),
            "pageup" => self.library_across(-page),
            "pagedown" => self.library_across(page),
            "home" => self.library_first_piece(0, true),
            "end" => self.library_first_piece(count - 1, false),
            _ => return false,
        };
        let Some(target) = target else { return true };
        if command && !mods.shift {
            self.views.library.cursor = Some(target);
        } else if target != Spot::Plate(0) && !matches!(target, Spot::More(_)) {
            self.library_select(target, false, mods.shift);
        } else {
            self.views.library.cursor = Some(target);
        }
        self.views.library.reveal = true;
        self.core.keyboard_focus = true;
        cx.notify();
        true
    }

    /// The pieces of the keyboard's board, and where the keyboard is among them.
    fn library_cursor_board(&self) -> (u32, Vec<Hit>, Option<usize>) {
        let cursor = self.views.library.cursor.unwrap_or(Spot::Plate(0));
        let b = self.library_board_of(cursor).min(self.library_board_count().saturating_sub(1));
        let mut pieces = Vec::new();
        self.library_pieces(b, &mut pieces);
        let at = pieces.iter().position(|h| h.spot == cursor);
        (b, pieces, at)
    }

    /// The piece `by` places along the shelves from the keyboard's (onto the next or previous board past an end).
    fn library_step(&self, by: i32) -> Option<Spot> {
        let (b, pieces, at) = self.library_cursor_board();
        let Some(at) = at else { return pieces.first().map(|h| h.spot) };
        match at as i64 + i64::from(by) {
            i if i < 0 => b.checked_sub(1).and_then(|b| self.library_first_piece(b, false)),
            i if i as usize >= pieces.len() => self.library_first_piece(b + 1, true),
            i => Some(pieces[i as usize].spot),
        }
    }

    /// The piece on the board `by` boards away nearest across from the keyboard's.
    fn library_across(&self, by: i64) -> Option<Spot> {
        let (b, pieces, at) = self.library_cursor_board();
        let x = at.map_or(f32::MIN, |a| pieces[a].rect.center().x);
        let last = i64::from(self.library_board_count()) - 1;
        let to = (i64::from(b) + by).clamp(0, last) as u32;
        let mut there = Vec::new();
        self.library_pieces(to, &mut there);
        let near = there.iter().min_by(|a, c| (a.rect.center().x - x).abs().total_cmp(&(c.rect.center().x - x).abs()));
        near.map(|h| h.spot)
    }

    /// The first (or last) piece of board `b`.
    fn library_first_piece(&self, b: u32, first: bool) -> Option<Spot> {
        if b >= self.library_board_count() {
            return None;
        }
        let mut pieces = Vec::new();
        self.library_pieces(b, &mut pieces);
        // The shown folder's own plate stands for nothing to select.
        let mut pieces = pieces.iter().map(|h| h.spot).filter(|&s| s != Spot::Plate(0));
        if first { pieces.next() } else { pieces.next_back() }
    }

    /// Type-ahead: selects the next volume (after the keyboard's, or from it with `skip_current` false) whose name
    /// starts with `prefix` (lowercase), on the first shelf or a subfolder's shelf that is read.
    pub(in crate::list) fn library_type_ahead(&mut self, prefix: &str, skip_current: bool, cx: &mut Context<Self>) {
        let mut spots: Vec<Spot> = Vec::new();
        let lib = &*self.views.library;
        spots.extend((0..lib.files.len() as u32).map(|k| Spot::Book(0, k)));
        for s in 1..=lib.dirs.len() as u32 {
            spots.push(Spot::Plate(s));
            let b = self.library_board_of(Spot::Plate(s));
            let mut pieces = Vec::new();
            self.library_pieces(b, &mut pieces);
            spots.extend(pieces.iter().filter(|h| matches!(h.spot, Spot::Book(..))).map(|h| h.spot));
        }
        if spots.is_empty() {
            return;
        }
        let start =
            lib.cursor.and_then(|c| spots.iter().position(|&s| s == c)).map_or(0, |i| i + skip_current as usize);
        let n = spots.len();
        let found = (0..n)
            .map(|k| spots[(start + k) % n])
            .find(|&s| self.library_lower(s).is_some_and(|n| n.starts_with(prefix)));
        if let Some(spot) = found {
            self.library_select(spot, false, false);
            self.views.library.reveal = true;
            self.core.keyboard_focus = true;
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
        let _ = list.update(cx, |l, cx| l.library_mouse_down(e, window, cx));
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let over = hb.is_hovered(window);
            let _ = list.update(cx, |l, cx| l.library_mouse_move(e, over, cx));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let p = V2::from_point(e.position);
            let _ = list.update(cx, |l, cx| l.library_mouse_up(p, cx));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |l, cx| l.library_wheel(e, cx));
        cx.stop_propagation();
    });
}
