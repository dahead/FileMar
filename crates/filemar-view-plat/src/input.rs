//! The mouse in the platformer view: a click on an item makes the character find its way there by itself, a double
//! click opens the file or enters the folder at once, a click on the search dog goes to its match, Ctrl+click tags it, Shift+click tags
//! everything from the item tagged last to it (with Ctrl added to what is tagged), a click on a free spot goes to the
//! floor below it; the right button opens the context menu of the clicked item (or of the folder), the middle button
//! opens a clicked folder in a new tab. A drag from a selected item carries the selection out of the level, one from
//! the highlighted target (with nothing selected) carries that. Clicks on the bars (breadcrumbs, progress strip) and
//! on open panels work as well; Ctrl+wheel zooms the level, the wheel scrolls an open list. Resting over an item shows
//! its tooltip. A press on the character picks it up: it hangs from the pointer and is put down on the floor below
//! where the button goes up (zoomed out, across the level).

use super::act::Act;
use super::player::Lifted;
use super::{Overlay, Plat, Stage};
use crate::model::{OPENING_W, Spot, TILE_PX};
use crate::theme as tp;
use filemar_fs::listing::{ItemIx, SelectMode};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use gpui::App;
use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent, Window};

const T: f32 = TILE_PX as f32;
/// How far around an item a click still hits it (level pixels).
const SLACK: f32 = 3.0;

/// An item drawn under the pointer and where it is drawn (level pixels).
#[derive(Clone, Copy)]
pub(crate) struct ItemHit {
    pub(crate) item: ItemIx,
    pub(crate) rect: Rect,
}

impl Stage<'_> {
    /// Whether a press at window position `p` picks the character up: it lies on the character.
    fn holds_character(&self, p: V2) -> bool {
        let feet = self.player_screen();
        let k = T * self.paint.px;
        let (dx, up) = (tp::LIFT_REACH_X * k, tp::LIFT_REACH_UP * k);
        Rect::from_min_max(v2(feet.x - dx, feet.y - up), v2(feet.x + dx, feet.y)).contains(p)
    }

    /// The item drawn under window position `p`.
    pub(crate) fn item_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<ItemIx> {
        self.item_hit(vcx, p).map(|hit| hit.item)
    }

    /// The item drawn under window position `p` and where.
    pub(crate) fn item_hit(&self, vcx: &ViewRead<'_>, p: V2) -> Option<ItemHit> {
        let q = self.level_point(p);
        self.course.level_items(vcx)?.targets().find_map(|t| {
            let spot = self.flights.shown(vcx, t.item, t.spot);
            let (x, y) = (spot.x * T, spot.y * T);
            // Most items are ruled out by their place alone.
            if (x - q.x).abs() > OPENING_W * T {
                return None;
            }
            let h = self.exhibit(vcx, t.item).height();
            let half = h / 2.0;
            let rect = Rect::from_min_max(v2(x - half - SLACK, y - h - SLACK), v2(x + half + SLACK, y + SLACK));
            rect.contains(q).then_some(ItemHit { item: t.item, rect })
        })
    }

    /// The spot under window position `p`, on the floor there or the next one below.
    fn floor_at(&self, p: V2) -> Spot {
        let q = self.level_point(p);
        self.course.level.floor_under(Spot { x: q.x / T, y: q.y / T })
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
        if e.button == MouseButton::Left && stage!(self).holds_character(p) {
            // Picked up: the character hangs from the pointer until the button goes up.
            self.player.lifted = Some(Lifted { at: p });
            self.player.auto = None;
            self.player.release_keys();
            self.screen.moved_once = true;
            return vcx.notify();
        }
        let hit = stage!(self).item_under(&vcx.read(), p);
        match e.button {
            MouseButton::Left => {
                self.screen.moved_once = true;
                let plain = !(e.modifiers.shift || e.modifiers.control || e.modifiers.platform);
                // The dog leads to its match, also from before another item.
                if plain && stage!(self).dog_under(p) {
                    let goal = self.dog.goal(vcx, &self.course).map(|t| t.item);
                    if goal.is_some() && goal != hit {
                        self.act(vcx, Act::FollowDog, cx);
                        return;
                    }
                }
                match hit {
                    Some(item) if e.modifiers.shift => {
                        let add = e.modifiers.control || e.modifiers.platform;
                        self.exhibits.select_range(vcx, item, if add { SelectMode::Add } else { SelectMode::Replace });
                    }
                    Some(item) if e.modifiers.control || e.modifiers.platform => self.exhibits.toggle(vcx, item),
                    Some(item) => {
                        // A drag from a selected item carries the selection; with nothing selected, one from the
                        // highlighted target carries it.
                        let r = vcx.read();
                        let drags = r.core.sel().is_selected(item)
                            || (!r.core.has_selection() && self.course.focus_item(&r) == Some(item));
                        vcx.core.pointer_mut().drag_armed = drags;
                        let Some(spot) = self.course.item_spot(&vcx.read(), item) else {
                            return vcx.notify();
                        };
                        vcx.core.select().set_cursor(Some(item));
                        if e.click_count >= 2 {
                            self.use_there(vcx, item, spot);
                        } else {
                            self.go_to(vcx, spot, Some(item));
                        }
                    }
                    None => {
                        let mut spot = stage!(self).floor_at(p);
                        spot.x = spot.x.clamp(1.0, self.course.level.width - 1.0);
                        self.go_to(vcx, spot, None);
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

    /// A button went up: the press can no longer start a drag, and a character held by the mouse is put down on the
    /// floor below the pointer.
    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, _: &MouseUpEvent, _: &mut App) -> bool {
        vcx.core.pointer_mut().drag_armed = false;
        if let Some(lifted) = self.player.lifted.take() {
            let spot = stage!(self).floor_at(lifted.at);
            self.player.body.place_on(&self.course.level, spot);
            self.player.last = None;
            vcx.notify();
        }
        false
    }

    /// The pointer moved: a frame follows while it is over an item or just left one, so the tooltip shows once it
    /// rests and goes with it.
    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if let Some(lifted) = &mut self.player.lifted {
            lifted.at = p;
            vcx.notify();
            return None;
        }
        let hovered = if over { stage!(self).item_under(&vcx.read(), p) } else { None };
        if hovered != self.hover.hovered() || hovered.is_some() {
            vcx.notify();
        }
        None
    }

    /// With Ctrl the wheel zooms the level, wherever it is (the list counts the notches and asks the view's zoom);
    /// else it scrolls an open panel.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollEvent, _: &mut App) -> bool {
        if e.modifiers.control || e.modifiers.platform {
            return true;
        }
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
