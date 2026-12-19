//! The mouse in the platformer view: a click on a file or a house makes the character run there by itself (jumping
//! up steps and pedestals on its own), a double click also opens the file or enters the house, Ctrl+click tags it,
//! Shift+click tags everything from the item tagged last to it (with Ctrl added to what is tagged), a click on free
//! ground runs to that spot; the right button opens the context menu of the clicked item (or of the folder),
//! the middle button opens a clicked house in a new tab. A file in front of a house is hit before the house. Clicks on the bars (breadcrumbs, progress strip) and on open panels work as
//! well; the wheel scrolls an open list.

use super::act::Act;
use super::auto::Arrival;
use super::{Overlay, Plat, Stage};
use crate::model::{GROUND, TERRACE, TILE_PX};
use crate::theme as tp;
use filemar_fs::listing::{ItemIx, SelectMode};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_mouse::{PressTo, ViewMouse};
use gpui::App;
use gpui::{MouseButton, MouseDownEvent, ScrollDelta, ScrollEvent, Window};

const T: f32 = TILE_PX as f32;

impl Stage<'_> {
    /// The item drawn under window position `p`: a file in front, else a house behind.
    pub(crate) fn item_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<ItemIx> {
        let l = self.course.level_items(vcx)?;
        if let Some(o) = self.object_under(vcx, p) {
            return Some(o.item);
        }
        let q = self.level_point(p);
        let x = q.x / T;
        let h = l.house(l.house_at(x)?)?;
        let base = GROUND - TERRACE;
        let top = base - crate::model::house_height(self.watch.count(vcx, h.item));
        (q.y >= top * T && q.y <= base * T).then_some(h.item)
    }

    /// The object drawn under window position `p`.
    fn object_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<&crate::model::Object> {
        let q = self.level_point(p);
        let slack = 3.0;
        self.course.level.objects.iter().find(|o| {
            let (x, y) = (o.x * T, o.y * T);
            let h = self.exhibit(vcx, o.item).height();
            let half = h / 2.0;
            Rect::from_min_max(v2(x - half - slack, y - h - slack), v2(x + half + slack, y + slack)).contains(q)
        })
    }
}

impl ViewMouse for Plat {
    /// The view takes the keyboard itself; an open rename stays as it is.
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::ViewAlone
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        window.focus(vcx.core.focus(), cx);
        // A reload since the last frame: the level is rebuilt before a hit is mapped to an item.
        self.sync(vcx);
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if !matches!(self.screen.overlay, Overlay::None) {
            let act = self.screen.panel_click(&vcx.read(), p, e.button, self.course.level_items(&vcx.read()).is_some());
            self.act(vcx, act, cx);
            return vcx.notify();
        }
        if self.camera.transition.is_some() {
            return;
        }
        if e.button == MouseButton::Left
            && let Some(act) = self.screen.hud_click(&vcx.read(), p, self.paint.area)
        {
            self.act(vcx, act, cx);
            return vcx.notify();
        }
        let hit = stage!(self).item_under(&vcx.read(), p);
        match e.button {
            MouseButton::Left => {
                self.screen.moved_once = true;
                match hit {
                    Some(item) if e.modifiers.shift => {
                        let add = e.modifiers.control || e.modifiers.platform;
                        self.exhibits.select_range(vcx, item, if add { SelectMode::Add } else { SelectMode::Replace });
                    }
                    Some(item) if e.modifiers.control || e.modifiers.platform => self.exhibits.toggle(vcx, item),
                    Some(item) if e.click_count >= 2 && self.course.focus_aims(&vcx.read(), item) => {
                        self.use_aimed(vcx, item);
                    }
                    Some(item) => {
                        // Runs to the file (or stack) or house of the item (a double click opens or enters it there).
                        let Some(x) = self.course.item_x(&vcx.read(), item) else { return vcx.notify() };
                        vcx.core.select().set_cursor(Some(item));
                        let arrival = if e.click_count >= 2 { Arrival::Use } else { Arrival::Select };
                        self.player.run_to(x, Some(vcx.core.content().named_ref(item)), arrival);
                    }
                    None => {
                        let q = stage!(self).level_point(p);
                        let x = (q.x / T).clamp(1.0, self.course.level.width - 1.0);
                        self.player.run_to(x, None, Arrival::Select);
                    }
                }
            }
            MouseButton::Right => return self.act(vcx, Act::Context(hit, p), cx),
            MouseButton::Middle => {
                if let Some(item) = hit
                    && vcx.core.listing().item(item).is_dir()
                    && let Some(place) = vcx.item_place(item)
                {
                    vcx.emit(ViewEvent::OpenInNewTab(place));
                }
            }
            _ => {}
        }
        vcx.notify();
    }

    /// The wheel scrolls an open panel.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollEvent, _: &mut App) -> bool {
        let lines = match e.delta {
            ScrollDelta::Lines(d) => d.y,
            ScrollDelta::Pixels(d) => f32::from(d.y) / tp::LIST_ROW,
        };
        if self.screen.panel_scroll(lines) {
            vcx.notify();
        }
        false
    }
}
