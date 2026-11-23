//! Click-to-move: the character runs by itself to a clicked object or spot, jumps up to a ledge when it is close
//! below it and drops through a ledge to reach the ground, so no jumping skill is needed. Any movement key takes
//! over again; a goal not reached in a few seconds is given up.

use super::super::FileList;
use crate::theme::plat as tp;
use filemar_core::plat::body::Input;
use filemar_core::plat::level::GROUND;

/// Where the character runs to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub x: f32,
    /// The floor of the goal.
    pub y: f32,
    /// The item there (it becomes the cursor), and whether to interact with it on arrival.
    pub item: Option<u32>,
    pub then_use: bool,
    pub started: f64,
}

impl FileList {
    /// Runs to the file or house of list item `item` (`then_use`: opens or enters it there).
    pub(super) fn plat_run_to_item(&mut self, item: u32, then_use: bool) {
        let l = &self.plat.level;
        let file = l.objects.iter().find(|o| o.item == item).map(|o| (o.x, o.y));
        let Some((x, y)) = file.or_else(|| l.houses.iter().find(|h| h.item == item).map(|h| (h.x, GROUND))) else {
            return;
        };
        self.sel.cursor = Some(item);
        self.plat_run_to(x, y, Some(item), then_use);
    }

    /// Runs to `(x, y)` (tiles).
    pub(super) fn plat_run_to(&mut self, x: f32, y: f32, item: Option<u32>, then_use: bool) {
        self.plat.auto = Some(Goal { x, y, item, then_use, started: crate::anim::now() });
        self.plat.moved_once = true;
        self.plat.last = None;
    }

    /// The input of the auto-walk this step (`None`: none is running, or it just ended).
    pub(super) fn plat_auto_input(&mut self, now: f64) -> Option<Input> {
        let g = self.plat.auto?;
        let b = self.plat.body;
        let dx = g.x - b.x;
        if (now - g.started) as f32 > tp::AUTO_MAX {
            self.plat.auto = None;
            return None;
        }
        let same_floor = (b.y - g.y).abs() < 0.3;
        if dx.abs() < tp::AUTO_NEAR && b.grounded && same_floor {
            self.plat.auto = None;
            self.plat.body.vx = 0.0;
            if let Some(item) = g.item {
                self.sel.cursor = Some(item);
                if g.then_use {
                    self.plat.pending_use = Some(item);
                }
            }
            return None;
        }
        let higher = g.y < b.y - 0.3;
        let lower = g.y > b.y + 0.3;
        // Walking, not running, close before a jump up, so the character lands on the ledge instead of flying past.
        let run = !higher || dx.abs() > 3.0;
        let mut input = Input { dir: 0.0, run, jump_held: higher && !b.grounded && b.vy < 0.0, ..Default::default() };
        if dx.abs() > tp::AUTO_NEAR {
            input.dir = dx.signum();
        }
        if higher && b.grounded && dx.abs() < tp::AUTO_JUMP {
            (input.jump_pressed, input.jump_held) = (true, true);
        }
        if lower && b.grounded && b.y < GROUND && dx.abs() < 0.8 {
            input.drop = true;
        }
        Some(input)
    }
}
