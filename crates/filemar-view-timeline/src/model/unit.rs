//! The time units of the timeline, from seconds to centuries.

use serde::{Deserialize, Serialize};

/// The unit of time one tower of the skyline holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum TimeUnit {
    Years,
    Months,
    Days,
    Hours,
}

impl TimeUnit {
    /// Coarsest first.
    pub(crate) const ALL: [TimeUnit; 4] = [TimeUnit::Years, TimeUnit::Months, TimeUnit::Days, TimeUnit::Hours];

    /// The average length of one unit in seconds (boundaries come from [`calendar`]).
    pub(crate) fn seconds(self) -> f64 {
        match self {
            TimeUnit::Years => 365.2425 * 86_400.0,
            TimeUnit::Months => 365.2425 * 86_400.0 / 12.0,
            TimeUnit::Days => 86_400.0,
            TimeUnit::Hours => 3600.0,
        }
    }

    /// The next coarser unit (the context row above this unit's labels).
    pub(crate) fn coarser(self) -> Option<TimeUnit> {
        match self {
            TimeUnit::Years => None,
            TimeUnit::Months => Some(TimeUnit::Years),
            TimeUnit::Days => Some(TimeUnit::Months),
            TimeUnit::Hours => Some(TimeUnit::Days),
        }
    }

    /// The next finer unit.
    pub(crate) fn finer(self) -> Option<TimeUnit> {
        match self {
            TimeUnit::Years => Some(TimeUnit::Months),
            TimeUnit::Months => Some(TimeUnit::Days),
            TimeUnit::Days => Some(TimeUnit::Hours),
            TimeUnit::Hours => None,
        }
    }
}
