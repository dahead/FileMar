//! Click-to-move: the character finds its way by itself to a clicked item or spot, over platforms, jumps, lifts and
//! springs ([`Trip`]); a goal too far for that it vanishes to and appears at. Any movement key takes over again.

use super::course::Course;
use super::player::PlayerControl;
use super::puffs::Puffs;
use crate::model::{Guidance, Input, Level, Pace, QUICK, Spot, Trip};
use filemar_view::core::NamedRef;
use filemar_view::view_cx::ViewMut;

/// Where the character goes by itself.
#[derive(Clone, Debug)]
pub(super) struct Goal {
    trip: Trip,
    /// The item there.
    item: Option<NamedRef>,
}

impl Goal {
    pub(crate) fn spot(&self) -> Spot {
        self.trip.goal()
    }

    /// The level was laid out anew.
    pub(crate) fn plan_anew(&mut self) {
        self.trip.plan_anew();
    }
}

impl PlayerControl {
    /// Goes to `spot`, to item `item`.
    pub(crate) fn go_to(&mut self, spot: Spot, item: Option<NamedRef>) {
        self.auto = Some(Goal { trip: Trip::new(spot, QUICK), item });
        self.last = None;
    }

    /// Vanishes and appears at `spot`.
    pub(crate) fn appear_at(&mut self, level: &Level, spot: Spot, pace: Pace, puffs: &mut Puffs) {
        let from = self.body.spot();
        self.auto = None;
        self.body.place_on(level, spot);
        puffs.jump(from, self.body.spot(), pace);
    }

    /// The input of the walk to the goal for a step of `dt` seconds in `course`'s level (`None`: there is no goal, or
    /// the character just came to it).
    pub(crate) fn auto_input(
        &mut self,
        vcx: &mut ViewMut<'_>,
        course: &Course,
        (pace, dt): (Pace, f32),
        puffs: &mut Puffs,
    ) -> Option<Input> {
        let mut goal = self.auto.take()?;
        // The target file was removed: the walk stops. A refresh that renumbers the items finds it again by its name,
        // and the walk goes on to where it stands in the level now.
        let target = match goal.item.as_mut() {
            Some(item) => Some(vcx.core.resolve_named(item)?),
            None => None,
        };
        if let Some(spot) = target.and_then(|item| course.item_spot(&vcx.read(), item)) {
            goal.trip.turn_to(spot);
        }
        match goal.trip.guide(&course.level, &self.body, pace, dt) {
            Guidance::Go(input) => {
                self.auto = Some(goal);
                return Some(input);
            }
            Guidance::There => self.body.halt(),
            Guidance::Off => self.appear_at(&course.level, goal.spot(), pace, puffs),
        }
        if let Some(item) = target {
            vcx.core.select().set_cursor(Some(item));
        }
        None
    }
}
