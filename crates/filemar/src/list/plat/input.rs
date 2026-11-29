//! The mouse in the platformer view: a click on a file or a house makes the character run there by itself (jumping
//! up steps and pedestals on its own), a double click also opens the file or enters the house, Ctrl+click tags it, a click on
//! free ground runs to that spot; the right button opens the context menu of the clicked item (or of the folder),
//! the middle button opens a clicked house in a new tab. A file in front of a house is hit before the house. Clicks on the bars (breadcrumbs, progress strip) and on open panels work as
//! well; the wheel scrolls an open list.

use super::super::FileList;
use super::super::ListEvent;
use super::super::geom::{Rect, V2, v2};
use super::Overlay;
use super::Plat;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::plat as tp;
use filemar_fs::listing::ItemIx;
use filemar_scenes::plat::{GROUND, TERRACE, TILE_PX};
use gpui::{
    Context, DispatchPhase, Hitbox, MouseButton, MouseDownEvent, ScrollDelta, ScrollWheelEvent, WeakEntity, Window,
};

const T: f32 = TILE_PX as f32;

impl Plat {
    /// The item drawn under window position `p`: a file in front, else a house behind.
    pub(super) fn item_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<ItemIx> {
        let l = self.level_items(vcx)?;
        if let Some(k) = self.object_under(vcx, p) {
            return Some(l.objects[k].item);
        }
        let q = self.level_point(p);
        let x = q.x / T;
        let h = l.houses.get(l.house_at(x)?)?;
        let base = GROUND - TERRACE;
        let top = base - filemar_scenes::plat::house_height(self.count(vcx, h.item));
        (q.y >= top * T && q.y <= base * T).then_some(h.item)
    }

    /// The object (index in the level) drawn under window position `p`.
    fn object_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        let q = self.level_point(p);
        let slack = 3.0;
        self.course.level.objects.iter().position(|o| {
            let (x, y) = (o.x * T, o.y * T);
            let h = super::render::pic_height(self.pic(vcx, o.item));
            let half = h / 2.0;
            Rect::from_min_max(v2(x - half - slack, y - h - slack), v2(x + half + slack, y + slack)).contains(q)
        })
    }

    fn mouse_down(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        window.focus(vcx.core.focus(), cx);
        // A reload since the last frame: the level is rebuilt before a hit is mapped to an item.
        self.sync(vcx, cx);
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if !matches!(self.screen.overlay, Overlay::None) {
            return self.panel_click(vcx, p, e.button, cx);
        }
        if self.camera.transition.is_some() {
            return;
        }
        if e.button == MouseButton::Left && self.hud_click(vcx, p, cx) {
            return;
        }
        let hit = self.item_under(&vcx.read(), p);
        match e.button {
            MouseButton::Left => {
                self.screen.moved_once = true;
                match hit {
                    Some(item) if e.modifiers.control || e.modifiers.platform => self.toggle(vcx, item),
                    Some(item) if e.click_count >= 2 => {
                        if self.at_item(&vcx.read()) == Some(item) || self.house_item(&vcx.read()) == Some(item) {
                            self.use_aimed(vcx, item, cx);
                        } else {
                            self.run_to_item(vcx, item, true);
                        }
                    }
                    Some(item) => self.run_to_item(vcx, item, false),
                    None => {
                        let q = self.level_point(p);
                        let x = (q.x / T).clamp(1.0, self.course.level.width - 1.0);
                        self.run_to(x, None, false);
                    }
                }
            }
            MouseButton::Right => self.context_menu(vcx, hit, p, cx),
            MouseButton::Middle => {
                if let Some(item) = hit
                    && vcx.core.listing().item(item).is_dir()
                {
                    cx.emit(ListEvent::OpenInNewTab(vcx.item_path(item)));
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
        let _ = list.update(cx, |l, cx| l.with_views(cx, |v, vcx, cx| v.plat.mouse_down(vcx, e, window, cx)));
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let lines = match e.delta {
            ScrollDelta::Lines(d) => d.y,
            ScrollDelta::Pixels(d) => f32::from(d.y) / tp::LIST_ROW,
        };
        let _ = this.update(cx, |l, cx| l.with_views(cx, |v, _, cx| v.plat.panel_scroll(lines, cx)));
        cx.stop_propagation();
    });
}
