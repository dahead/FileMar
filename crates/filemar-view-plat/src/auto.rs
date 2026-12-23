//! Click-to-move: the character runs by itself to a clicked file, house or spot over the flat ground. Any movement
//! key takes over again; a goal not reached in a few seconds is given up.

use super::course::Course;
use super::player::PlayerControl;
use crate::model::{Facing, Input, Spot};
use crate::theme as tp;
use filemar_view::core::NamedRef;
use filemar_view::view_cx::ViewMut;

/// What happens to the item the character runs to once it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrival {
    /// It becomes the cursor.
    Select,
    /// It becomes the cursor and is opened or entered.
    Use,
}

/// Where the character runs to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub(crate) spot: Spot,
    /// The item there.
    pub(crate) item: Option<NamedRef>,
    pub(crate) arrival: Arrival,
    pub(crate) started: f64,
}

impl PlayerControl {
    /// The input of the auto-walk this step in `course`'s level (`None`: none is running, or it just ended).
    pub(crate) fn auto_input(&mut self, vcx: &mut ViewMut<'_>, course: &Course, now: f64) -> Option<Input> {
        let mut g = self.auto?;
        // The target file was removed: the walk stops. A refresh that renumbers the items finds it again by its name,
        // and the walk goes on to where it stands in the level built since.
        let before = g.item;
        let target = g.item.as_mut().map(|r| vcx.core.resolve_named(r));
        if target == Some(None) {
            self.auto = None;
            return None;
        }
        if g.item != before {
            if let Some(spot) = target.flatten().and_then(|item| course.item_spot(&vcx.read(), item)) {
                g.spot = spot;
            }
            self.auto = Some(g);
        }
        let b = self.body;
        let dx = g.spot.x - b.x();
        if (now - g.started) as f32 > tp::AUTO_MAX {
            self.auto = None;
            return None;
        }
        if dx.abs() < tp::AUTO_NEAR && b.grounded() {
            self.auto = None;
            self.body.halt();
            if let Some(item) = target.flatten() {
                vcx.core.select().set_cursor(Some(item));
                match g.arrival {
                    Arrival::Select => {}
                    Arrival::Use => self.pending_use = Some(item),
                }
            }
            return None;
        }
        let dir = (dx.abs() > tp::AUTO_NEAR).then(|| Facing::of(dx));
        Some(Input { dir, run: dx.abs() > 3.0, jump_held: !b.grounded() && b.vy() < 0.0, jump_pressed: false })
    }
}
