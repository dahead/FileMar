//! The timeline view (mode `"Timeline"`), UI-free: the shown items as a skyline along one time axis, oldest
//! first. [`TimeUnit`] is the unit of a tower (years, months, days, hours), offered only where it fits the folder's
//! time span and chosen by [`automatic`] from the [`Shape`] each unit gives the items; [`calendar`] finds the local
//! calendar boundaries of a unit; [`skyline`] builds the towers.

mod axis_time;
mod calendar;
mod skyline;
mod unit;
pub(crate) use axis_time::{AxisTime, TimeSpan};
pub(crate) use unit::TimeUnit;

/// A unit fits a time span when the span covers at least two and at most this many of its units.
pub(crate) const MAX_UNITS: usize = 1000;

/// The units that fit the times `sorted` (ascending), coarsest first: those covering 2 to [`MAX_UNITS`] units from
/// the first time to the last. A span within one hour (or no times) still gets hours, so the switch is never empty.
pub(crate) fn fitting(sorted: &[AxisTime]) -> Vec<TimeUnit> {
    let fits = |u| match (sorted.first(), sorted.last()) {
        (Some(&first), Some(&last)) => (2..=MAX_UNITS).contains(&calendar::count(first, last, u, MAX_UNITS + 1)),
        _ => false,
    };
    let fit: Vec<TimeUnit> = TimeUnit::ALL.into_iter().filter(|&u| fits(u)).collect();
    if fit.is_empty() { vec![TimeUnit::Hours] } else { fit }
}

/// What a unit makes of the items: its towers (units holding items) and its jumps (empty units skipped between
/// two towers, each a little extra space).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub towers: usize,
    pub jumps: usize,
}

/// The shape of `unit` for `sorted` (times ascending): one pass, calendar math only where a unit ends.
pub(crate) fn shape(sorted: &[AxisTime], unit: TimeUnit) -> Shape {
    let mut shape = Shape::default();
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

/// The unit shown when the folder has none of its own, for `items` items: of the `shapes` whose skyline `fits` the
/// view and whose towers hold [`STACK`] items on average, the one that tells the items apart best (most towers);
/// else the coarsest that fits the view (three files on three days: days, not hours); else the coarsest. `shapes`
/// are the fitting units, coarsest first.
pub(crate) fn automatic(shapes: &[(TimeUnit, Shape)], items: usize, fits: impl Fn(&Shape) -> bool) -> TimeUnit {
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
pub(crate) use calendar::{
    count as count_units, floor as floor_to_unit, label as unit_label, next as next_unit, span as unit_span,
};
pub(crate) use skyline::Skyline;
