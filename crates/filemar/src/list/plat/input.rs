//! The mouse in the platformer view: a click on a file or a house makes the character run there by itself (jumping
//! up to a ledge on its own), a double click also opens the file or enters the house, Ctrl+click tags it, a click on
//! free ground runs to that spot; the right button opens the context menu of the clicked item (or of the folder),
//! the middle button opens a clicked house in a new tab. A file in front of a house is hit before the house. Clicks on the bars (breadcrumbs, progress strip) and on open panels work as
//! well; the wheel scrolls an open list.

use super::super::FileList;
use super::super::ListEvent;
use super::super::geom::{Rect, V2, v2};
use super::Overlay;
use crate::theme::plat as tp;
use filemar_core::plat::level::{GROUND, LEDGE, TILE_PX, WAY_UP_X};
use gpui::{
    Context, DispatchPhase, Hitbox, MouseButton, MouseDownEvent, ScrollDelta, ScrollWheelEvent, WeakEntity, Window,
};

const T: f32 = TILE_PX as f32;

impl FileList {
    /// The item drawn under window position `p`: a file in front, else a house behind.
    pub(super) fn plat_item_under(&self, p: V2) -> Option<u32> {
        if let Some(k) = self.plat_object_under(p) {
            return Some(self.plat.level.objects[k].item);
        }
        let q = self.plat_from_screen(p);
        let x = q.x / T;
        let h = self.plat.level.houses.get(self.plat.level.house_at(x)?)?;
        let top = GROUND - filemar_core::plat::house::height(self.plat_count(h.item));
        (q.y >= top * T && q.y <= GROUND * T).then_some(h.item)
    }

    /// The object (index in the level) drawn under window position `p`.
    fn plat_object_under(&self, p: V2) -> Option<usize> {
        let q = self.plat_from_screen(p);
        let slack = 3.0;
        self.plat.level.objects.iter().position(|o| {
            let (x, y) = (o.x * T, o.y * T);
            let s = super::render::object_scale(self.listing.item(o.item as usize).size);
            let (half, h) = (8.0 * s, 16.0 * s);
            Rect::from_min_max(v2(x - half - slack, y - h - slack), v2(x + half + slack, y + slack)).contains(q)
        })
    }

    fn plat_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let p = V2::from_point(e.position);
        self.pointer.pos = p;
        if !matches!(self.plat.overlay, Overlay::None) {
            return self.plat_panel_click(p, e.button, cx);
        }
        if self.plat.transition.is_some() {
            return;
        }
        if e.button == MouseButton::Left && self.plat_hud_click(p, cx) {
            return;
        }
        let hit = self.plat_item_under(p);
        match e.button {
            MouseButton::Left => {
                self.plat.moved_once = true;
                match hit {
                    Some(item) if e.modifiers.control || e.modifiers.platform => {
                        self.sel.toggle(item);
                        self.sel.cursor = Some(item);
                    }
                    Some(item) if e.click_count >= 2 => {
                        if self.plat_at_item() == Some(item) || self.plat_house_item() == Some(item) {
                            self.plat_use(item, cx);
                        } else {
                            self.plat_run_to_item(item, true);
                        }
                    }
                    Some(item) => self.plat_run_to_item(item, false),
                    None => {
                        let q = self.plat_from_screen(p);
                        let x = (q.x / T).clamp(1.0, self.plat.level.width - 1.0);
                        let on_ledge = q.y < (LEDGE + 0.5) * T && self.plat.level.ledge_at(x, LEDGE).is_some();
                        let near_way = (x - WAY_UP_X).abs() < 1.5 || (x - self.plat.level.way_on_x()).abs() < 1.5;
                        let y = if on_ledge && !near_way { LEDGE } else { GROUND };
                        self.plat_run_to(x, y, None, false);
                    }
                }
            }
            MouseButton::Right => self.plat_context_menu(hit, p, cx),
            MouseButton::Middle => {
                if let Some(item) = hit
                    && self.listing.item(item as usize).is_dir()
                {
                    cx.emit(ListEvent::OpenInNewTab(self.item_path(item as usize)));
                }
            }
            _ => {}
        }
        cx.notify();
    }
}

/// The window-level mouse listeners of a platformer frame.
pub(in crate::list) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| l.plat_mouse_down(e, window, cx));
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let lines = match e.delta {
            ScrollDelta::Lines(d) => d.y,
            ScrollDelta::Pixels(d) => f32::from(d.y) / tp::LIST_ROW,
        };
        let _ = this.update(cx, |l, cx| l.plat_panel_scroll(lines, cx));
        cx.stop_propagation();
    });
}
