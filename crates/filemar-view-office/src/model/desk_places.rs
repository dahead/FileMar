//! Where on the desk the things stand that the user can move ([`DeskPlaces`]): the cup, the glass of water and the
//! reading glasses. They never stand in each other or in what has its fixed place.

use serde::{Deserialize, Serialize};

/// A thing on the desk that can be moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeskThing {
    Cup,
    Water,
    Glasses,
}

impl DeskThing {
    const ALL: [DeskThing; 3] = [DeskThing::Cup, DeskThing::Water, DeskThing::Glasses];

    /// The room it needs around its middle, in meters.
    fn radius(self) -> f32 {
        match self {
            DeskThing::Cup => 0.055,
            DeskThing::Water => 0.045,
            DeskThing::Glasses => 0.085,
        }
    }
}

/// A place on the table top, in meters as the room is: x to the right, z towards the user.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredDeskSpot")]
pub struct DeskSpot {
    x: f32,
    z: f32,
}

/// A place as a file holds it, wherever its numbers lie.
#[derive(Deserialize)]
struct StoredDeskSpot {
    x: f32,
    z: f32,
}

impl From<StoredDeskSpot> for DeskSpot {
    fn from(stored: StoredDeskSpot) -> DeskSpot {
        DeskSpot::new(stored.x, stored.z)
    }
}

impl DeskSpot {
    /// The part of the table top things can stand on.
    const X: (f32, f32) = (-1.9, 1.46);
    const Z: (f32, f32) = (0.12, 0.84);

    /// The place at `x` and `z`, moved onto the table where they lie beside it.
    pub fn new(x: f32, z: f32) -> DeskSpot {
        // A value that is no number passes `clamp`, but is no place.
        let within = |value: f32, (low, high): (f32, f32)| if value.is_nan() { low } else { value.clamp(low, high) };
        DeskSpot { x: within(x, Self::X), z: within(z, Self::Z) }
    }

    pub fn x(self) -> f32 {
        self.x
    }

    pub fn z(self) -> f32 {
        self.z
    }

    /// The place so far to the right and towards the user.
    #[must_use]
    pub fn shifted(self, right: f32, near: f32) -> DeskSpot {
        DeskSpot::new(self.x + right, self.z + near)
    }

    /// The nearest place at least `away` from `other`.
    fn beside(self, other: DeskSpot, away: f32) -> DeskSpot {
        /// A little more, so that rounding does not leave the two touching.
        const MORE: f32 = 1.01;
        let (x, z) = (self.x - other.x, self.z - other.z);
        let far = x.hypot(z);
        if far >= away {
            return self;
        }
        let (x, z) = if far > f32::EPSILON { (x / far, z / far) } else { (1.0, 0.0) };
        DeskSpot::new(other.x + x * away * MORE, other.z + z * away * MORE)
    }
}

/// What has its fixed place, with the room it needs: monitor, keyboard and mouse, the timer with its key and card, the
/// radio, the sticky notes, the calendar to tear off, the lamp and the plant.
const FIXED: [(DeskSpot, f32); 13] = [
    (DeskSpot { x: -1.5, z: 0.42 }, 0.13),
    (DeskSpot { x: -1.48, z: 0.73 }, 0.09),
    (DeskSpot { x: -1.27, z: 0.76 }, 0.09),
    (DeskSpot { x: -1.02, z: 0.76 }, 0.05),
    (DeskSpot { x: -0.56, z: 0.4 }, 0.06),
    (DeskSpot { x: 0.36, z: 0.32 }, 0.055),
    (DeskSpot { x: 0.445, z: 0.375 }, 0.03),
    (DeskSpot { x: 0.23, z: 0.35 }, 0.06),
    (DeskSpot { x: 0.7, z: 0.28 }, 0.14),
    (DeskSpot { x: 0.62, z: 0.5 }, 0.07),
    (DeskSpot { x: 1.0, z: 0.27 }, 0.075),
    (DeskSpot { x: 1.33, z: 0.24 }, 0.085),
    (DeskSpot { x: -0.86, z: 0.24 }, 0.075),
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeskPlaces {
    cup: DeskSpot,
    water: DeskSpot,
    glasses: DeskSpot,
}

impl Default for DeskPlaces {
    fn default() -> DeskPlaces {
        DeskPlaces {
            cup: DeskSpot { x: -0.13, z: 0.4 },
            water: DeskSpot { x: -0.32, z: 0.36 },
            glasses: DeskSpot { x: 0.13, z: 0.52 },
        }
    }
}

impl DeskPlaces {
    pub fn of(&self, thing: DeskThing) -> DeskSpot {
        match thing {
            DeskThing::Cup => self.cup,
            DeskThing::Water => self.water,
            DeskThing::Glasses => self.glasses,
        }
    }

    /// The places while `thing` is held over `spot`.
    #[must_use]
    pub fn held(mut self, thing: DeskThing, spot: DeskSpot) -> DeskPlaces {
        match thing {
            DeskThing::Cup => self.cup = spot,
            DeskThing::Water => self.water = spot,
            DeskThing::Glasses => self.glasses = spot,
        }
        self
    }

    /// The places after `thing` was put down at `spot`, or where there is room beside it.
    #[must_use]
    pub fn put(self, thing: DeskThing, spot: DeskSpot) -> DeskPlaces {
        /// Pushed on from one thing it may stand in the next; in a corner that finds no end.
        const PUSHES: usize = 30;
        let others = DeskThing::ALL.into_iter().filter(|other| *other != thing);
        let taken: Vec<(DeskSpot, f32)> =
            FIXED.into_iter().chain(others.map(|other| (self.of(other), other.radius()))).collect();
        let mut at = spot;
        for _ in 0..PUSHES {
            let free = taken.iter().fold(at, |at, &(other, radius)| at.beside(other, radius + thing.radius()));
            if free == at {
                return self.held(thing, at);
            }
            at = free;
        }
        // No room there: it goes back.
        self
    }
}
