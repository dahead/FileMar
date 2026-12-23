//! The things in the office that have a place the user can choose ([`Furnishing`]), and where they are ([`Arrangement`]).
//! What stands on the same [`Base`] never stands in each other.

use super::picture_frame::{Frame, FrameCount};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

/// What a thing stands on or hangs at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// The table top.
    Table,
    /// The floor under the desk and before it.
    Floor,
    /// The wall behind the desk.
    Wall,
}

impl Base {
    /// Where it begins and ends, from left to right and from the wall (or, on it, from the ceiling) to the user.
    fn reach(self) -> [(f32, f32); 2] {
        match self {
            Base::Table => [(-2.0, 1.56), (0.03, 0.92)],
            // Between the legs of the desk.
            Base::Floor => [(-1.88, 1.44), (0.13, 1.0)],
            // Between window and light switch, desk and ceiling.
            Base::Wall => [(-2.39, 1.71), (0.02, 1.93)],
        }
    }
}

/// How far a thing is turned from how it stands in a new office, seen from above to the left; from -π to π.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct Heading(f32);

impl Heading {
    /// The steps the user turns things in: this many are once around.
    const STEPS: f32 = 48.0;

    pub fn radians(self) -> f32 {
        self.0
    }

    #[must_use]
    pub fn turned(self, steps: i8) -> Heading {
        Heading::from(self.0 + f32::from(steps) * TAU / Self::STEPS)
    }
}

impl From<f32> for Heading {
    fn from(radians: f32) -> Heading {
        if radians.is_finite() { Heading((radians + PI).rem_euclid(TAU) - PI) } else { Heading::default() }
    }
}

impl From<Heading> for f32 {
    fn from(heading: Heading) -> f32 {
        heading.0
    }
}

/// Where a thing is on its base, in meters as the room is: x to the right, z from the wall towards the user, or on the
/// wall from the ceiling down.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    x: f32,
    z: f32,
    #[serde(default)]
    heading: Heading,
}

impl Place {
    const fn new(x: f32, z: f32) -> Place {
        Place { x, z, heading: Heading(0.0) }
    }

    pub fn x(self) -> f32 {
        self.x
    }

    pub fn z(self) -> f32 {
        self.z
    }

    pub fn heading(self) -> Heading {
        self.heading
    }

    /// The place so far to the right and towards the user (on the wall: down).
    #[must_use]
    pub fn shifted(self, right: f32, near: f32) -> Place {
        Place { x: self.x + right, z: self.z + near, ..self }
    }

    #[must_use]
    pub fn turned(self, steps: i8) -> Place {
        Place { heading: self.heading.turned(steps), ..self }
    }
}

/// A round part of the base a thing takes, seen from its middle in a new office.
#[derive(Clone, Copy, Debug)]
struct Footing {
    x: f32,
    z: f32,
    radius: f32,
}

impl Footing {
    const fn new(x: f32, z: f32, radius: f32) -> Footing {
        Footing { x, z, radius }
    }

    /// Where it is for a thing at `place`.
    fn at(self, place: Place) -> Footing {
        let (sin, cos) = place.heading.radians().sin_cos();
        let (x, z) = (self.x * cos + self.z * sin, self.z * cos - self.x * sin);
        Footing { x: place.x + x, z: place.z + z, ..self }
    }

    /// How far to go to stand beside `other`; `None` where there is room.
    fn way_out(self, other: Footing) -> Option<(f32, f32)> {
        /// A little more, so that rounding does not leave the two touching.
        const MORE: f32 = 0.0005;
        let (x, z) = (self.x - other.x, self.z - other.z);
        let (far, away) = (x.hypot(z), self.radius + other.radius);
        if far >= away {
            return None;
        }
        let (x, z) = if far > f32::EPSILON { (x / far, z / far) } else { (1.0, 0.0) };
        let way = away + MORE - far;
        Some((x * way, z * way))
    }
}

/// A thing in the office that has a place the user can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Furnishing {
    Monitor,
    Keyboard,
    Mouse,
    /// The kitchen timer with its winding key and its card.
    Timer,
    /// The clock radio.
    Radio,
    /// The stack of sticky notes.
    StickyPad,
    /// The calendar to tear off.
    TearCalendar,
    /// The lamp on the desk.
    DeskLamp,
    Plant,
    /// The cup of coffee.
    Cup,
    /// The glass of water.
    Water,
    /// The reading glasses.
    Glasses,
    /// The tape measure, with which the user begins and ends placing things.
    TapeMeasure,
    /// The picture frames; how many of them are there is up to the user.
    FirstFrame,
    SecondFrame,
    ThirdFrame,
    /// The computer's tower under the desk.
    Tower,
    /// The waste basket.
    Basket,
    /// The calendar on the wall.
    WallCalendar,
    /// The pinboard with all that hangs on it.
    Pinboard,
    /// The clock with hands on the wall.
    WallClock,
    /// The picture of the four seasons, on which the user chooses the one outside.
    SeasonsPicture,
}

impl Furnishing {
    pub const ALL: [Furnishing; 22] = [
        Furnishing::Monitor,
        Furnishing::Keyboard,
        Furnishing::Mouse,
        Furnishing::Timer,
        Furnishing::Radio,
        Furnishing::StickyPad,
        Furnishing::TearCalendar,
        Furnishing::DeskLamp,
        Furnishing::Plant,
        Furnishing::Cup,
        Furnishing::Water,
        Furnishing::Glasses,
        Furnishing::TapeMeasure,
        Furnishing::FirstFrame,
        Furnishing::SecondFrame,
        Furnishing::ThirdFrame,
        Furnishing::Tower,
        Furnishing::Basket,
        Furnishing::WallCalendar,
        Furnishing::Pinboard,
        Furnishing::WallClock,
        Furnishing::SeasonsPicture,
    ];

    pub fn base(self) -> Base {
        match self {
            Furnishing::Monitor | Furnishing::Keyboard | Furnishing::Mouse | Furnishing::Timer => Base::Table,
            Furnishing::Radio | Furnishing::StickyPad | Furnishing::TearCalendar | Furnishing::DeskLamp => Base::Table,
            Furnishing::Plant | Furnishing::Cup | Furnishing::Water | Furnishing::Glasses | Furnishing::TapeMeasure => {
                Base::Table
            }
            Furnishing::FirstFrame | Furnishing::SecondFrame | Furnishing::ThirdFrame => Base::Table,
            Furnishing::Tower | Furnishing::Basket => Base::Floor,
            Furnishing::WallCalendar | Furnishing::Pinboard => Base::Wall,
            Furnishing::WallClock | Furnishing::SeasonsPicture => Base::Wall,
        }
    }

    /// Which picture frame it is, if it is one.
    pub fn frame(self) -> Option<Frame> {
        Frame::ALL.into_iter().find(|frame| frame.furnishing() == self)
    }

    /// Whether it can be turned: what hangs on the wall cannot.
    pub fn turns(self) -> bool {
        match self.base() {
            Base::Table | Base::Floor => true,
            Base::Wall => false,
        }
    }

    /// Where it is in a new office.
    pub const fn home(self) -> Place {
        match self {
            Furnishing::Monitor => Place::new(-1.5145, 0.418),
            Furnishing::Keyboard => Place::new(-1.36, 0.74),
            Furnishing::Mouse => Place::new(-1.0215, 0.76),
            Furnishing::Timer => Place::new(0.4, 0.2),
            Furnishing::Radio => Place::new(0.72, 0.18),
            Furnishing::StickyPad => Place::new(-0.6, 0.66),
            Furnishing::TearCalendar => Place::new(1.03, 0.17),
            Furnishing::DeskLamp => Place::new(1.36, 0.2),
            Furnishing::Plant => Place::new(-0.86, 0.24),
            Furnishing::Cup => Place::new(-0.42, 0.27),
            Furnishing::Water => Place::new(-0.2, 0.24),
            Furnishing::Glasses => Place::new(-0.72, 0.84),
            Furnishing::TapeMeasure => Place::new(-0.75, 0.5),
            Furnishing::FirstFrame => Place::new(0.03, 0.17),
            Furnishing::SecondFrame => Place::new(-0.64, 0.17),
            Furnishing::ThirdFrame => Place::new(1.21, 0.42),
            Furnishing::Tower => Place::new(-1.48, 0.5),
            Furnishing::Basket => Place::new(0.98, 0.5),
            Furnishing::WallCalendar => Place::new(-0.9, 1.15),
            Furnishing::Pinboard => Place::new(0.44, 1.17),
            Furnishing::WallClock => Place::new(-1.98, 0.5),
            Furnishing::SeasonsPicture => Place::new(-1.55, 0.95),
        }
    }

    /// The parts of its base it takes.
    fn footings(self) -> &'static [Footing] {
        const fn round(radius: f32) -> [Footing; 1] {
            [Footing::new(0.0, 0.0, radius)]
        }
        match self {
            Furnishing::Monitor => const { &round(0.13) },
            Furnishing::Keyboard => const { &[Footing::new(-0.12, -0.01, 0.09), Footing::new(0.09, 0.02, 0.09)] },
            Furnishing::Mouse => const { &round(0.05) },
            Furnishing::Timer => {
                const { &[Footing::new(0.0, 0.0, 0.055), Footing::new(0.085, 0.055, 0.03), Footing::new(-0.13, 0.03, 0.06)] }
            }
            Furnishing::Radio => {
                const {
                    &[
                        Footing::new(-0.075, -0.012, 0.085),
                        Footing::new(0.0, 0.0, 0.085),
                        Footing::new(0.075, 0.012, 0.085),
                    ]
                }
            }
            Furnishing::StickyPad => const { &round(0.07) },
            Furnishing::TearCalendar => const { &round(0.075) },
            Furnishing::DeskLamp => const { &round(0.085) },
            Furnishing::Plant => const { &round(0.075) },
            Furnishing::Cup => const { &round(0.055) },
            Furnishing::Water => const { &round(0.045) },
            Furnishing::Glasses => const { &round(0.085) },
            Furnishing::TapeMeasure => const { &round(0.045) },
            // Each stands turned a little towards the user already, with a strut behind it.
            Furnishing::FirstFrame | Furnishing::SecondFrame => {
                const {
                    &[
                        Footing::new(-0.058, 0.014, 0.04),
                        Footing::new(0.0, 0.0, 0.04),
                        Footing::new(0.058, -0.014, 0.04),
                        Footing::new(-0.01, -0.05, 0.035),
                    ]
                }
            }
            Furnishing::ThirdFrame => {
                const {
                    &[
                        Footing::new(-0.054, -0.026, 0.04),
                        Footing::new(0.0, 0.0, 0.04),
                        Footing::new(0.054, 0.026, 0.04),
                        Footing::new(0.022, -0.045, 0.035),
                    ]
                }
            }
            Furnishing::Tower => {
                const { &[Footing::new(-0.02, -0.12, 0.13), Footing::new(0.0, 0.0, 0.13), Footing::new(0.02, 0.12, 0.13)] }
            }
            Furnishing::Basket => const { &round(0.155) },
            Furnishing::WallCalendar => {
                const { &[Footing::new(0.0, -0.3, 0.3), Footing::new(0.0, 0.0, 0.3), Footing::new(0.0, 0.3, 0.3)] }
            }
            Furnishing::Pinboard => {
                const { &[Footing::new(-0.36, 0.0, 0.62), Footing::new(0.0, 0.0, 0.62), Footing::new(0.36, 0.0, 0.62)] }
            }
            Furnishing::WallClock => const { &round(0.16) },
            Furnishing::SeasonsPicture => const { &round(0.23) },
        }
    }

    /// How far from the edges of its base its middle stays, across and along.
    fn margins(self) -> (f32, f32) {
        /// The screen reaches further back than its foot.
        const SCREEN: f32 = 0.2;
        match self {
            Furnishing::Monitor => (SCREEN, SCREEN),
            Furnishing::WallCalendar => (0.3, 0.6),
            Furnishing::Pinboard => (0.98, 0.63),
            _ => {
                let around = self.footings().iter().map(|part| part.x.hypot(part.z) + part.radius).fold(0.0, f32::max);
                (around, around)
            }
        }
    }

    /// The place on its base nearest to `place`.
    fn on_base(self, place: Place) -> Place {
        // A value that is no number passes `clamp`, but is no place.
        let within = |value: f32, (low, high): (f32, f32), margin: f32, home: f32| {
            if value.is_nan() { home } else { value.clamp(low + margin, high - margin) }
        };
        let ([across, near], (aside, along), home) = (self.base().reach(), self.margins(), self.home());
        Place { x: within(place.x, across, aside, home.x), z: within(place.z, near, along, home.z), ..place }
    }
}

/// Where everything is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrangement([Place; Furnishing::ALL.len()]);

impl Default for Arrangement {
    fn default() -> Arrangement {
        Arrangement(Furnishing::ALL.map(Furnishing::home))
    }
}

impl Arrangement {
    pub fn of(&self, thing: Furnishing) -> Place {
        self.0[thing as usize]
    }

    /// The places while `thing` is held over `place`.
    #[must_use]
    pub fn held(mut self, thing: Furnishing, place: Place) -> Arrangement {
        self.0[thing as usize] = thing.on_base(place);
        self
    }

    /// The places after `thing` was put down at `place`, or where there is room beside it. Of the picture frames only
    /// `frames` are there and take room.
    #[must_use]
    pub fn put(self, thing: Furnishing, place: Place, frames: FrameCount) -> Arrangement {
        /// Pushed on from one thing it may stand in the next; in a corner that finds no end.
        const PUSHES: usize = 60;
        let others = Furnishing::ALL.into_iter().filter(|other| *other != thing && other.base() == thing.base());
        let others = others.filter(|other| frames.is_there(*other));
        let taken: Vec<Footing> =
            others.flat_map(|other| other.footings().iter().map(move |part| part.at(self.of(other)))).collect();
        let mut at = thing.on_base(place);
        for _ in 0..PUSHES {
            let parts = thing.footings().iter().flat_map(|part| taken.iter().map(|other| part.at(at).way_out(*other)));
            let ways: Vec<(f32, f32)> = parts.flatten().collect();
            let Some(way) = ways.into_iter().max_by(|one, other| one.0.hypot(one.1).total_cmp(&other.0.hypot(other.1)))
            else {
                return self.held(thing, at);
            };
            at = thing.on_base(at.shifted(way.0, way.1));
        }
        // No room there: it goes back.
        self
    }
}

impl Serialize for Arrangement {
    /// Only what is not where it is in a new office.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let moved = Furnishing::ALL.into_iter().filter(|thing| self.of(*thing) != thing.home());
        serializer.collect_map(moved.map(|thing| (thing, self.of(thing))))
    }
}

impl<'de> Deserialize<'de> for Arrangement {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Arrangement, D::Error> {
        let stored = BTreeMap::<Furnishing, Place>::deserialize(deserializer)?;
        let places = stored.iter().fold(Arrangement::default(), |places, (thing, place)| places.held(*thing, *place));
        // What the user hung somewhere may be where another thing, new since then, would hang: that one gives way.
        let at_home =
            Furnishing::ALL.into_iter().filter(|thing| thing.base() == Base::Wall && !stored.contains_key(thing));
        Ok(at_home.fold(places, |places, thing| places.put(thing, thing.home(), FrameCount::default())))
    }
}
