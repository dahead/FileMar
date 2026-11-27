//! Click-to-move: the character runs by itself to a clicked file, house or spot, jumps where higher terrain stands
//! in its way (a step or a pedestal, never more than a tile) and walks off lower floors, so no jumping skill is
//! needed. Any movement key takes over again; a goal not reached in a few seconds is given up.

use super::super::FileList;
use crate::theme::plat as tp;
use filemar_core::plat::body::{HALF_W, Input};
use filemar_core::plat::terrain::EPS;

/// Where the character runs to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub x: f32,
    /// The item there (it becomes the cursor), and whether to open or enter it on arrival.
    pub item: Option<u32>,
    pub then_use: bool,
    pub started: f64,
}

impl FileList {
    /// Runs to the file (or stack) or house of list item `item` (`then_use`: opens or enters it there).
    pub(super) fn plat_run_to_item(&mut self, item: u32, then_use: bool) {
        let l = &self.views.plat.level;
        let file = l.objects.iter().find(|o| o.item == item).map(|o| o.x);
        let Some(x) = file.or_else(|| l.houses.iter().find(|h| h.item == item).map(|h| h.x)) else { return };
        self.core.sel.cursor = Some(item);
        self.plat_run_to(x, Some(item), then_use);
    }

    /// Runs to `x` (tiles).
    pub(super) fn plat_run_to(&mut self, x: f32, item: Option<u32>, then_use: bool) {
        self.views.plat.auto = Some(Goal { x, item, then_use, started: crate::anim::now() });
        self.views.plat.moved_once = true;
        self.views.plat.last = None;
    }

    /// The input of the auto-walk this step (`None`: none is running, or it just ended).
    pub(super) fn plat_auto_input(&mut self, now: f64) -> Option<Input> {
        let g = self.views.plat.auto?;
        let b = self.views.plat.body;
        let dx = g.x - b.x;
        if (now - g.started) as f32 > tp::AUTO_MAX {
            self.views.plat.auto = None;
            return None;
        }
        if dx.abs() < tp::AUTO_NEAR && b.grounded {
            self.views.plat.auto = None;
            self.views.plat.body.vx = 0.0;
            if let Some(item) = g.item {
                self.core.sel.cursor = Some(item);
                if g.then_use {
                    self.views.plat.pending_use = Some(item);
                }
            }
            return None;
        }
        let dir = if dx.abs() > tp::AUTO_NEAR { dx.signum() } else { 0.0 };
        let ahead = b.x + dir * (HALF_W + tp::AUTO_JUMP);
        let blocked = dir != 0.0 && self.views.plat.level.top(ahead, ahead) < b.y - EPS;
        let jump = blocked && b.grounded;
        Some(Input { dir, run: dx.abs() > 3.0, jump_held: jump || (!b.grounded && b.vy < 0.0), jump_pressed: jump })
    }
}
