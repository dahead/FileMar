//! The timeline view (`ViewMode::Timeline`), UI-free: the shown items as a skyline along one time axis, oldest
//! first. [`TimeUnit`] is the unit of a tower (years, months, days, hours), offered only where it fits the folder's
//! time span and chosen by [`automatic`] from the [`Shape`] each unit gives the items; [`calendar`] finds the local
//! calendar boundaries of a unit; [`skyline`] builds the towers.

pub mod calendar;
pub mod skyline;

use crate::tr_mark;
use serde::{Deserialize, Serialize};

/// The unit of time one tower of the skyline holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimeUnit {
    Years,
    Months,
    Days,
    Hours,
}

/// A unit fits a time span when the span covers at least two and at most this many of its units.
pub const MAX_UNITS: usize = 1000;

impl TimeUnit {
    /// Coarsest first.
    pub const ALL: [TimeUnit; 4] = [TimeUnit::Years, TimeUnit::Months, TimeUnit::Days, TimeUnit::Hours];

    /// The name shown in the switch and the menus (message id, translated with `t`).
    pub fn label(self) -> &'static str {
        match self {
            TimeUnit::Years => tr_mark!("timeline.years"),
            TimeUnit::Months => tr_mark!("timeline.months"),
            TimeUnit::Days => tr_mark!("timeline.days"),
            TimeUnit::Hours => tr_mark!("timeline.hours"),
        }
    }

    /// The average length of one unit in seconds (boundaries come from [`calendar`]).
    pub fn seconds(self) -> f64 {
        match self {
            TimeUnit::Years => 365.2425 * 86_400.0,
            TimeUnit::Months => 365.2425 * 86_400.0 / 12.0,
            TimeUnit::Days => 86_400.0,
            TimeUnit::Hours => 3600.0,
        }
    }

    /// The next coarser unit (the context row above this unit's labels).
    pub fn coarser(self) -> Option<TimeUnit> {
        match self {
            TimeUnit::Years => None,
            TimeUnit::Months => Some(TimeUnit::Years),
            TimeUnit::Days => Some(TimeUnit::Months),
            TimeUnit::Hours => Some(TimeUnit::Days),
        }
    }

    /// The next finer unit.
    pub fn finer(self) -> Option<TimeUnit> {
        match self {
            TimeUnit::Years => Some(TimeUnit::Months),
            TimeUnit::Months => Some(TimeUnit::Days),
            TimeUnit::Days => Some(TimeUnit::Hours),
            TimeUnit::Hours => None,
        }
    }
}

/// The units that fit the time span `first..=last` (Unix seconds), coarsest first: those covering 2 to
/// [`MAX_UNITS`] units. A span within one hour still gets hours, so the switch is never empty.
pub fn fitting(first: i64, last: i64) -> Vec<TimeUnit> {
    let fit: Vec<TimeUnit> = TimeUnit::ALL
        .into_iter()
        .filter(|&u| (2..=MAX_UNITS).contains(&calendar::count(first, last, u, MAX_UNITS + 1)))
        .collect();
    if fit.is_empty() { vec![TimeUnit::Hours] } else { fit }
}

/// What a unit makes of the items: its towers (units holding items) and its jumps (empty units skipped between
/// two towers, each a little extra space).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub towers: usize,
    pub jumps: usize,
}

/// The shape of `unit` for `sorted` (times ascending): one pass, calendar math only where a unit ends.
pub fn shape(sorted: &[i64], unit: TimeUnit) -> Shape {
    let mut shape = Shape::default();
    let mut end = i64::MIN;
    for &t in sorted {
        if t >= end {
            if shape.towers > 0 && calendar::floor(t, unit) != end {
                shape.jumps += 1;
            }
            shape.towers += 1;
            end = calendar::next(t, unit);
        }
    }
    shape
}

/// Items a tower of the automatic unit holds on average at least: a skyline of stacks, not of single items.
const STACK: usize = 2;

/// The unit shown when the folder has none of its own, for `items` items: of the `shapes` whose skyline `fits` the
/// view and whose towers hold [`STACK`] items on average, the one that tells the items apart best (most towers);
/// else the coarsest that fits the view (three files on three days: days, not hours); else the coarsest. `shapes`
/// are the fitting units, coarsest first.
pub fn automatic(shapes: &[(TimeUnit, Shape)], items: usize, fits: impl Fn(&Shape) -> bool) -> TimeUnit {
    // Reversed: of equal counts, `max_by_key` keeps the last, which is then the coarsest.
    let stacked = shapes
        .iter()
        .rev()
        .filter(|(_, s)| fits(s) && s.towers * STACK <= items)
        .max_by_key(|(_, s)| s.towers)
        .map(|s| s.0);
    stacked
        .or_else(|| shapes.iter().find(|(_, s)| fits(s)).map(|s| s.0))
        .or_else(|| shapes.first().map(|s| s.0))
        .unwrap_or(TimeUnit::Hours)
}
