//! The files changed on each day ([`DayCounts`], a [`DayTotals`] per day) and the color steps of the heatmap
//! ([`HeatLevel`]): the days with files split into fifths by their counts.

use filemar_fs::day::{Day, DayRange, Year};
use std::collections::HashMap;

/// Files and their bytes: of a day, or of several.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DayTotals {
    pub(crate) files: u64,
    pub(crate) bytes: u64,
}

impl DayTotals {
    /// One more file of `size` bytes.
    pub(super) fn add_file(&mut self, size: u64) {
        self.files += 1;
        self.bytes += size;
    }

    fn plus(self, other: DayTotals) -> DayTotals {
        DayTotals { files: self.files + other.files, bytes: self.bytes + other.bytes }
    }
}

/// A day with files.
#[derive(Clone, Copy, Debug)]
struct DayCount {
    day: Day,
    totals: DayTotals,
}

/// The color step of a day with files: the fifth its count lies in among all days with files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeatLevel(u8);

impl HeatLevel {
    /// The number of steps.
    pub(crate) const COUNT: usize = 5;

    /// The step's place, the weakest first: `0..COUNT`.
    pub(crate) fn index(self) -> usize {
        usize::from(self.0)
    }
}

/// The days with files, in order, the years they lie in (newest first) and the thresholds of the color steps.
#[derive(Clone, Debug, Default)]
pub(crate) struct DayCounts {
    days: Vec<DayCount>,
    years: Vec<Year>,
    /// A day with more files than `steps[k]` is at least step `k + 1`; any day with files is at least step 0.
    steps: [u64; HeatLevel::COUNT - 1],
}

impl DayCounts {
    /// The counts of the days in `map`.
    pub(super) fn new(map: HashMap<Day, DayTotals>) -> DayCounts {
        let mut days: Vec<DayCount> = map.into_iter().map(|(day, totals)| DayCount { day, totals }).collect();
        days.sort_unstable_by_key(|d| d.day);
        let mut years: Vec<Year> = days.iter().map(|d| d.day.year()).collect();
        years.dedup();
        years.reverse();
        // The steps split the days with files into fifths by their counts.
        let mut counts: Vec<u64> = days.iter().map(|d| d.totals.files).collect();
        counts.sort_unstable();
        let mut steps = [0; HeatLevel::COUNT - 1];
        if !counts.is_empty() {
            for (k, step) in steps.iter_mut().enumerate() {
                *step = counts[(counts.len() * (k + 1) / HeatLevel::COUNT).min(counts.len() - 1)];
            }
        }
        DayCounts { days, years, steps }
    }

    /// The files of `day` (none where nothing changed).
    pub(crate) fn get(&self, day: Day) -> DayTotals {
        match self.days.binary_search_by_key(&day, |d| d.day) {
            Ok(i) => self.days[i].totals,
            Err(_) => DayTotals::default(),
        }
    }

    /// The color step of a day with these files; `None` for a day without files.
    pub(crate) fn level(&self, day: DayTotals) -> Option<HeatLevel> {
        (day.files > 0).then(|| HeatLevel(self.steps.iter().filter(|&&s| day.files > s).count() as u8))
    }

    /// The years holding days with files, newest first.
    pub(crate) fn years(&self) -> &[Year] {
        &self.years
    }

    /// The days from the first to the last one with files.
    pub(crate) fn bounds(&self) -> Option<DayRange> {
        Some(DayRange::new(self.days.first()?.day, self.days.last()?.day))
    }

    /// The files of the days in `range`.
    pub(crate) fn sum(&self, range: DayRange) -> DayTotals {
        let start = self.days.partition_point(|d| d.day < range.first());
        let days = self.days[start..].iter().take_while(|d| d.day <= range.last());
        days.fold(DayTotals::default(), |sum, d| sum.plus(d.totals))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.days.is_empty()
    }
}
