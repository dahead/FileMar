//! Click-to-move: the character runs by itself to a clicked file, house or spot, jumps where higher terrain stands
//! in its way (a step or a pedestal, never more than a tile) and walks off lower floors, so no jumping skill is
//! needed. Any movement key takes over again; a goal not reached in a few seconds is given up.

use super::super::content::ItemRef;
use super::Plat;
use crate::list::view_cx::ViewMut;
use crate::theme::plat as tp;
use filemar_core::listing::ItemIx;
use filemar_core::plat::body::{HALF_W, Input};
use filemar_core::plat::terrain::EPS;

/// Where the character runs to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub x: f32,
    /// The item there (it becomes the cursor), and whether to open or enter it on arrival.
    pub item: Option<ItemRef>,
    pub then_use: bool,
    pub started: f64,
}

impl Plat {
    /// Runs to the file (or stack) or house of list item `item` (`then_use`: opens or enters it there).
    pub(super) fn run_to_item(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx, then_use: bool) {
        let Some(l) = self.level_items(&vcx.read()) else { return };
        let file = l.objects.iter().find(|o| o.item == item).map(|o| o.x);
        let Some(x) = file.or_else(|| l.houses.iter().find(|h| h.item == item).map(|h| h.x)) else { return };
        vcx.core.sel.cursor = Some(item);
        self.run_to(x, Some(vcx.core.item_ref(item)), then_use);
    }

    /// Runs to `x` (tiles).
    pub(super) fn run_to(&mut self, x: f32, item: Option<ItemRef>, then_use: bool) {
        self.auto = Some(Goal { x, item, then_use, started: crate::anim::now() });
        self.moved_once = true;
        self.last = None;
    }

    /// The input of the auto-walk this step (`None`: none is running, or it just ended).
    pub(super) fn auto_input(&mut self, vcx: &mut ViewMut<'_>, now: f64) -> Option<Input> {
        let g = self.auto?;
        // The target file was removed or renumbered (a refresh): the walk stops.
        let target = g.item.map(|r| vcx.core.resolve(r));
        if target == Some(None) {
            self.auto = None;
            return None;
        }
        let b = self.body;
        let dx = g.x - b.x;
        if (now - g.started) as f32 > tp::AUTO_MAX {
            self.auto = None;
            return None;
        }
        if dx.abs() < tp::AUTO_NEAR && b.grounded {
            self.auto = None;
            self.body.vx = 0.0;
            if let Some(item) = target.flatten() {
                vcx.core.sel.cursor = Some(item);
                if g.then_use {
                    self.pending_use = Some(item);
                }
            }
            return None;
        }
        let dir = if dx.abs() > tp::AUTO_NEAR { dx.signum() } else { 0.0 };
        let ahead = b.x + dir * (HALF_W + tp::AUTO_JUMP);
        let blocked = dir != 0.0 && self.level.top(ahead, ahead) < b.y - EPS;
        let jump = blocked && b.grounded;
        Some(Input { dir, run: dx.abs() > 3.0, jump_held: jump || (!b.grounded && b.vy < 0.0), jump_pressed: jump })
    }
}
