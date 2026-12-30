//! The timeline view (mode `"Timeline"`), UI-free: the shown items as a skyline along one time axis, oldest
//! first. [`TimeUnit`] is the unit of a tower (years, months, days, hours), offered only where it parts the folder's
//! items and chosen by [`automatic`] from the [`Shape`] each unit gives them; [`calendar`] finds the local calendar
//! boundaries of a unit; [`skyline`] builds the towers, [`Pitch`] apart, each a stack of segments in one column or, in
//! a wide tower, several ([`columns`]).

mod axis_time;
mod calendar;
mod class;
mod columns;
mod ix;
mod pitch;
mod skyline;
mod unit;
pub(crate) use axis_time::{AxisTime, LabelRow, Stretch, UnitSpan, When};
pub(crate) use class::StackClass;
pub(crate) use columns::Room;
pub(crate) use ix::{ColumnIx, Ix, PosVec, SkyPos, Span, TowerIx};
pub(crate) use pitch::Pitch;
pub(crate) use unit::TimeUnit;

/// The unit a folder starts with covers at most this many units from the first time to the last; the user zooms on to
/// any finer one.
const MAX_UNITS: usize = 1000;

/// For [`count_units`]: every unit is counted.
pub(crate) const NO_CAP: usize = usize::MAX;

/// The units that part the known times `sorted` (ascending), coarsest first: the first time and the last stand in
/// different ones. A span within one hour (or no times) still gets hours, so the switch is never empty.
pub(crate) fn fitting(sorted: &[AxisTime]) -> Vec<TimeUnit> {
    let parts = |u| match (sorted.first(), sorted.last()) {
        (Some(&first), Some(&last)) => calendar::floor(first, u) != calendar::floor(last, u),
        _ => false,
    };
    let fit: Vec<TimeUnit> = TimeUnit::ALL.into_iter().filter(|&u| parts(u)).collect();
    if fit.is_empty() { vec![TimeUnit::Hours] } else { fit }
}

/// What a unit makes of the items: its towers (units holding items) and its jumps (empty units skipped between
/// two towers, each a little extra space).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub towers: usize,
    pub jumps: usize,
    /// Units from the first dated tower to the last, empty ones included, counted up to one beyond [`MAX_UNITS`].
    spanned: usize,
}

impl Shape {
    /// Whether a folder may start with it: the skyline skips not too many units to give an overview.
    fn is_overview(&self) -> bool {
        self.spanned <= MAX_UNITS
    }
}

/// The shape of `unit` for the known times `sorted` (ascending), with a tower more for items without a date
/// (`undated`): one pass, calendar math only where a unit ends.
pub(crate) fn shape(sorted: &[AxisTime], undated: bool, unit: TimeUnit) -> Shape {
    let spanned = match (sorted.first(), sorted.last()) {
        (Some(&first), Some(&last)) => calendar::count(first, last, unit, MAX_UNITS + 1),
        _ => 0,
    };
    let mut shape = Shape { towers: usize::from(undated), jumps: 0, spanned };
    // The end of the last tower's unit.
    let mut end: Option<AxisTime> = None;
    for &t in sorted {
        if end.is_none_or(|e| t >= e) {
            if end.is_some_and(|e| calendar::floor(t, unit) != e) {
                shape.jumps += 1;
            }
            shape.towers += 1;
            end = Some(calendar::next(t, unit));
        }
    }
    shape
}

/// Items a tower of the automatic unit holds on average at least: a skyline of stacks, not of single items.
const STACK: usize = 2;

/// The unit shown when the folder has none of its own, for `items` items: of the `shapes` that give an overview, whose
/// skyline `fits` the view and whose towers hold [`STACK`] items on average, the one that tells the items apart best
/// (most towers); else the coarsest that fits the view (three files on three days: days, not hours); else the
/// coarsest. `shapes` are the fitting units, coarsest first.
pub(crate) fn automatic(shapes: &[(TimeUnit, Shape)], items: usize, fits: impl Fn(&Shape) -> bool) -> TimeUnit {
    let overviews = || shapes.iter().filter(|(_, s)| s.is_overview());
    // Reversed: of equal counts, `max_by_key` keeps the last, which is then the coarsest.
    let stacked = overviews().rev().filter(|(_, s)| fits(s) && s.towers * STACK <= items).max_by_key(|(_, s)| s.towers);
    stacked
        .or_else(|| overviews().find(|(_, s)| fits(s)))
        .or_else(|| overviews().next())
        .map_or(TimeUnit::Hours, |(unit, _)| *unit)
}
pub(crate) use calendar::{count as count_units, floor as floor_to_unit, label as unit_label, next as next_unit};
pub(crate) use skyline::{LanePoint, Skyline, Tower};
