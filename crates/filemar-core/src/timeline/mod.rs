//! The timeline view (`ViewMode::Timeline`), UI-free: the shown items stand on one horizontal time lane, oldest
//! left, newest right. [`TimeUnit`] is the lane's unit (years, months, days, hours), offered only where it fits the
//! folder's time span; [`calendar`] finds the local calendar boundaries of a unit; [`lane`] places the cards on the
//! lane and merges those that do not fit next to each other into stacks.

pub mod calendar;
pub mod lane;

use crate::tr_mark;
use serde::{Deserialize, Serialize};

/// The unit of the time lane: its labels, and the scale it starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimeUnit {
    Years,
    Months,
    Days,
    Hours,
}

/// A unit fits a time span when the span covers at least two and at most this many of its units.
pub const MAX_UNITS: usize = 1000;
/// The automatic unit is the fitting one whose count of units lies nearest to this.
const PREFERRED_UNITS: f64 = 12.0;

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

    /// The average length of one unit in seconds (the scale of the lane; boundaries come from [`calendar`]).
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

/// The unit shown for the span when the folder has none of its own: the fitting unit whose count of units is
/// nearest to a dozen (on a logarithmic scale).
pub fn automatic(first: i64, last: i64) -> TimeUnit {
    let score = |u: TimeUnit| {
        let n = calendar::count(first, last, u, MAX_UNITS + 1).max(1) as f64;
        (n.ln() - PREFERRED_UNITS.ln()).abs()
    };
    fitting(first, last).into_iter().min_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(TimeUnit::Hours)
}

/// `unit` if it fits the span, else the automatic unit.
pub fn resolve(unit: Option<TimeUnit>, first: i64, last: i64) -> TimeUnit {
    match unit {
        Some(u) if fitting(first, last).contains(&u) => u,
        _ => automatic(first, last),
    }
}
