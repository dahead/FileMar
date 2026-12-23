//! The search dog: it runs ahead to where it is sent, along a route like the character's and by the same rules, and
//! sits down there, or sits puzzled when there is nothing to find. What is too far to run to it appears at.

use super::body::{Body, Facing, Pace};
use super::level::Level;
use super::route::{Guidance, Trip};
use super::spot::Spot;

/// The longest way it runs (seconds).
const PATIENCE: f32 = 3.0;

/// How it waits once it is where it was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wait {
    Sitting,
    /// It found nothing.
    Puzzled,
}

/// What it does.
#[derive(Clone, Debug)]
enum Mood {
    Running(Trip),
    Waiting,
}

/// What came of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DogStep {
    Runs,
    Waits,
    /// It vanished at the first spot and appeared where it was sent, the second.
    Appeared(Spot, Spot),
}

#[derive(Clone, Debug)]
pub(crate) struct Dog {
    body: Body,
    mood: Mood,
    /// Where it was sent and how it waits there.
    place: Spot,
    wait: Wait,
}

impl Dog {
    /// The dog sitting at `spot`.
    pub(crate) fn at(level: &Level, spot: Spot) -> Dog {
        let mut body = Body::at(spot);
        body.place_on(level, spot);
        Dog { place: body.spot(), body, mood: Mood::Waiting, wait: Wait::Sitting }
    }

    pub(crate) fn body(&self) -> &Body {
        &self.body
    }

    /// How it waits; `None` while it runs.
    pub(crate) fn waiting(&self) -> Option<Wait> {
        match self.mood {
            Mood::Running(_) => None,
            Mood::Waiting => Some(self.wait),
        }
    }

    /// Sends it to `place`, where it waits as `wait`; it stays with where it was sent before while that is at most
    /// `near` tiles away.
    pub(crate) fn send(&mut self, place: Spot, wait: Wait, near: f32) {
        self.wait = wait;
        if self.place.distance(place) > near {
            self.place = place;
            self.mood = Mood::Running(Trip::new(place, PATIENCE));
        }
    }

    /// Turns it towards `x` while it waits.
    pub(crate) fn look_to(&mut self, x: f32) {
        if matches!(self.mood, Mood::Waiting) {
            self.body.face(Facing::of(x - self.body.x()));
        }
    }

    /// The level was laid out anew: it stands on a floor of it and looks for its way again.
    pub(crate) fn settle(&mut self, level: &Level) {
        self.body.place_on(level, self.body.spot());
        self.mood = Mood::Running(Trip::new(self.place, PATIENCE));
    }

    /// Moves it for `dt` seconds; without a run (`Pace::AtOnce`) it is there at once.
    pub(crate) fn step(&mut self, level: &Level, pace: Pace, dt: f32) -> DogStep {
        let Mood::Running(trip) = &mut self.mood else { return DogStep::Waits };
        let guidance = match pace {
            Pace::Moving => trip.guide(level, &self.body, pace, dt),
            Pace::AtOnce => Guidance::Off,
        };
        match guidance {
            Guidance::Go(input) => {
                self.body.step(level, input, dt);
                DogStep::Runs
            }
            Guidance::There => {
                self.body.halt();
                self.mood = Mood::Waiting;
                DogStep::Waits
            }
            Guidance::Off => {
                let from = self.body.spot();
                self.body.place_on(level, self.place);
                self.mood = Mood::Waiting;
                DogStep::Appeared(from, self.body.spot())
            }
        }
    }
}
