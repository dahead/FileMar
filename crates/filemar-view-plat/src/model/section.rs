//! A section of a level: the lift in its shaft at the left, and the spring beside it on the ground. A lift's cabin
//! waits at the storey the character is at, so who walks into the shaft steps into it; it stops at the ground, in
//! every tunnel and at the platform beside the shaft in each storey above. The spring throws who jumps onto it
//! straight up through the open platforms onto the section's top storey.

use super::level::Span;
use super::spot::Spot;
use super::storey::SAME_HEIGHT;

/// A way up or down a shaft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Climb {
    Up,
    Down,
}

/// A lift: its shaft and the heights its cabin stops at.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lift {
    pub shaft: Span,
    /// From the top down, at least two.
    stops: Vec<f32>,
}

impl Lift {
    /// The lift in `shaft` stopping at `stops`; `None` where there is nowhere to go.
    pub(super) fn new(shaft: Span, mut stops: Vec<f32>) -> Option<Lift> {
        stops.sort_by(f32::total_cmp);
        (stops.len() > 1).then_some(Lift { shaft, stops })
    }

    /// The heights it stops at, from the top down.
    pub(crate) fn stops(&self) -> impl Iterator<Item = f32> + '_ {
        self.stops.iter().copied()
    }

    /// The middle of its shaft.
    pub(super) fn middle(&self) -> f32 {
        f32::midpoint(self.shaft.x0, self.shaft.x1)
    }

    /// The highest stop.
    pub(crate) fn top(&self) -> f32 {
        self.stops[0]
    }

    /// The lowest stop.
    pub(crate) fn bottom(&self) -> f32 {
        self.stops[self.stops.len() - 1]
    }

    /// Where the cabin waits for a character whose floor is at height `y`: the nearest stop.
    pub(crate) fn waiting(&self, y: f32) -> f32 {
        self.stops().min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs())).unwrap_or(y)
    }

    /// The next stop from height `y` on the way `climb`.
    pub(super) fn next_stop(&self, y: f32, climb: Climb) -> Option<f32> {
        match climb {
            Climb::Up => self.stops().filter(|&s| s < y - SAME_HEIGHT).max_by(f32::total_cmp),
            Climb::Down => self.stops().find(|&s| s > y + SAME_HEIGHT),
        }
    }
}

/// A spring on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spring {
    pub slot: Span,
    /// The middle of its slot on the ground.
    pub spot: Spot,
    /// The height of the platform it throws the character onto.
    pub top: f32,
}

/// A section of a level.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Section {
    /// `None` in a level of a single storey.
    pub lift: Option<Lift>,
    /// `None` where there are no platforms over the ground.
    pub spring: Option<Spring>,
}
