//! Click-to-move: the character runs by itself to a clicked file, house or spot, jumps where higher terrain stands
//! in its way (a step or a pedestal, never more than a tile) and walks off lower floors, so no jumping skill is
//! needed. Any movement key takes over again; a goal not reached in a few seconds is given up.

use super::super::core::NamedRef;
use super::Plat;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::plat as tp;
use filemar_fs::listing::ItemIx;
use filemar_scenes::plat::TERRAIN_EPS as EPS;
use filemar_scenes::plat::{HALF_W, Input};

/// Where the character runs to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub(crate) x: f32,
    /// The item there (it becomes the cursor), and whether to open or enter it on arrival.
    pub(crate) item: Option<NamedRef>,
    pub(crate) then_use: bool,
    pub(crate) started: f64,
}

impl Plat {
    /// Runs to the file (or stack) or house of list item `item` (`then_use`: opens or enters it there).
    pub(super) fn run_to_item(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx, then_use: bool) {
        let Some(x) = self.item_x(&vcx.read(), item) else { return };
        vcx.core.sel_mut().set_cursor(Some(item));
        self.run_to(x, Some(vcx.core.content().named_ref(item)), then_use);
    }

    /// Where the file (or stack) or house of list item `item` stands in the level (tiles).
    fn item_x(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<f32> {
        let l = self.level_items(vcx)?;
        let file = l.objects.iter().find(|o| o.item == item).map(|o| o.x);
        file.or_else(|| l.houses.iter().find(|h| h.item == item).map(|h| h.x))
    }

    /// Runs to `x` (tiles).
    pub(super) fn run_to(&mut self, x: f32, item: Option<NamedRef>, then_use: bool) {
        self.player.auto = Some(Goal { x, item, then_use, started: crate::anim::now() });
        self.screen.moved_once = true;
        self.player.last = None;
    }

    /// The input of the auto-walk this step (`None`: none is running, or it just ended).
    pub(super) fn auto_input(&mut self, vcx: &mut ViewMut<'_>, now: f64) -> Option<Input> {
        let mut g = self.player.auto?;
        // The target file was removed: the walk stops. A refresh that renumbers the items finds it again by its name,
        // and the walk goes on to where it stands in the level built since.
        let before = g.item;
        let target = g.item.as_mut().map(|r| vcx.core.content_mut().resolve_named(r));
        if target == Some(None) {
            self.player.auto = None;
            return None;
        }
        if g.item != before {
            if let Some(x) = target.flatten().and_then(|item| self.item_x(&vcx.read(), item)) {
                g.x = x;
            }
            self.player.auto = Some(g);
        }
        let b = self.player.body;
        let dx = g.x - b.x();
        if (now - g.started) as f32 > tp::AUTO_MAX {
            self.player.auto = None;
            return None;
        }
        if dx.abs() < tp::AUTO_NEAR && b.grounded() {
            self.player.auto = None;
            self.player.body.halt();
            if let Some(item) = target.flatten() {
                vcx.core.sel_mut().set_cursor(Some(item));
                if g.then_use {
                    self.player.pending_use = Some(item);
                }
            }
            return None;
        }
        let dir = if dx.abs() > tp::AUTO_NEAR { dx.signum() } else { 0.0 };
        let ahead = b.x() + dir * (HALF_W + tp::AUTO_JUMP);
        let blocked = dir != 0.0 && self.course.level.top(ahead, ahead) < b.y() - EPS;
        let jump = blocked && b.grounded();
        Some(Input { dir, run: dx.abs() > 3.0, jump_held: jump || (!b.grounded() && b.vy() < 0.0), jump_pressed: jump })
    }
}
