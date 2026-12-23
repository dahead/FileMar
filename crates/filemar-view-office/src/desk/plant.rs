//! The plant on the desk ([`Plant`]): its leaves swing when they are stroked (not with "Reduce motion").

use filemar_ui_base::anim::Motion;
use gpui::space::glam::{Affine3A, Vec2};
use std::rc::Rc;
use std::time::Duration;

/// A frame of the movement.
pub(super) const FRAME: Duration = Duration::from_millis(33);

/// One of its leaves, in the order of its model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LeafId(usize);

/// What of the plant is touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlantPart {
    Pot,
    Leaf(LeafId),
}

/// How far (radians) each leaf is bent: x away from its middle line, y aside.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sway(Rc<[Vec2]>);

impl Sway {
    /// The leaves with how each is turned around its own foot.
    pub(crate) fn leaves(&self) -> impl Iterator<Item = (LeafId, Affine3A)> + '_ {
        let turn = |bend: Vec2| Affine3A::from_rotation_x(bend.x) * Affine3A::from_rotation_z(bend.y);
        self.0.iter().enumerate().map(move |(index, bend)| (LeafId(index), turn(*bend)))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Leaf {
    bend: Vec2,
    /// Radians per second.
    speed: Vec2,
}

impl Leaf {
    fn is_still(self) -> bool {
        self.bend == Vec2::ZERO && self.speed == Vec2::ZERO
    }

    fn step(&mut self, seconds: f32) {
        /// How strongly a leaf swings back, and how fast it comes to rest.
        const SPRING: f32 = 70.0;
        const DAMPING: f32 = 5.0;
        const LEAST: Vec2 = Vec2::new(-0.5, -0.6);
        const MOST: Vec2 = Vec2::new(0.7, 0.6);
        /// With less than this it is at rest.
        const REST: f32 = 0.004;
        self.speed -= (self.bend * SPRING + self.speed * DAMPING) * seconds;
        self.bend = (self.bend + self.speed * seconds).clamp(LEAST, MOST);
        if self.bend.length() + self.speed.length() < REST {
            *self = Leaf::default();
        }
    }
}

pub(super) struct Plant {
    leaves: [Leaf; Plant::LEAVES],
    /// The time (seconds) they stand as they do.
    now: f64,
    /// When (seconds) they were last heard.
    rustled: Option<f64>,
}

impl Default for Plant {
    fn default() -> Plant {
        Plant { leaves: [Leaf::default(); Plant::LEAVES], now: 0.0, rustled: None }
    }
}

impl Plant {
    /// The leaves of its model.
    const LEAVES: usize = 27;

    pub(super) fn is_still(&self) -> bool {
        self.leaves.iter().all(|leaf| leaf.is_still())
    }

    /// Pushes the leaves by `push` (radians): the touched one most, its neighbors along, and all where it is the pot.
    pub(super) fn stroke(&mut self, part: PlantPart, push: Vec2, now: f64) {
        /// What each leaf gets of the push, and how much speed it makes.
        const ALL: f32 = 0.6;
        const TOUCHED: f32 = 1.0;
        const OTHERS: f32 = 0.28;
        const SPEED: f32 = 30.0;
        if self.is_still() {
            self.now = now;
        }
        for (index, leaf) in self.leaves.iter_mut().enumerate() {
            let share = match part {
                PlantPart::Pot => ALL,
                PlantPart::Leaf(LeafId(touched)) if touched == index => TOUCHED,
                PlantPart::Leaf(_) => OTHERS,
            };
            // No two leaves are alike.
            let own = 0.7 + (index % 3) as f32 * 0.2;
            leaf.speed += Vec2::new(push.x * own, push.y) * share * SPEED;
        }
    }

    /// Whether a stroke at `now` (seconds) is heard: a hand that goes on stroking rustles again only after a while.
    pub(super) fn rustles(&mut self, now: f64) -> bool {
        const AGAIN: f64 = 0.35;
        let is_heard = self.rustled.is_none_or(|last| now - last >= AGAIN);
        if is_heard {
            self.rustled = Some(now);
        }
        is_heard
    }

    /// Goes on until `now` (seconds).
    pub(super) fn step(&mut self, now: f64, motion: Motion) -> Sway {
        /// Longer steps would make the springs swing up.
        const STEP: f32 = 0.016;
        /// A longer pause between two frames counts as this long.
        const LONGEST: f32 = 0.12;
        if motion.transitions_off() {
            self.leaves = Default::default();
        }
        if !self.is_still() {
            let mut left = ((now - self.now) as f32).clamp(0.0, LONGEST);
            while left > 0.0 {
                self.leaves.iter_mut().for_each(|leaf| leaf.step(left.min(STEP)));
                left -= STEP;
            }
        }
        self.now = now;
        Sway(self.leaves.iter().map(|leaf| leaf.bend).collect())
    }
}
