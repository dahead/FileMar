//! The calendar hierarchy of the timeline's items, built once when the items change: positions in time order (the
//! undated items first, outside the axis), and for every [`Level`] the groups of consecutive positions sharing that
//! unit, each with its calendar period and its children one level finer. Kind counts are prefix sums and the next
//! picture of every position is precomputed, so a cluster's type bar and thumbnails cost O(1) however large it is.
//! Calendar conversions happen once per day, not per item.

use super::calendar::{self, start_of_day, unit_next, unit_start};
use super::{KINDS, Kind, LEVELS, Level};
use chrono::{Datelike, NaiveDate, Weekday};
use std::ops::Range;

/// One calendar unit holding items: positions `first..first + count`, period `start..end`, and its children at the
/// next finer level (`child..child + children` there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub first: u32,
    pub count: u32,
    pub start: i64,
    pub end: i64,
    pub child: u32,
    pub children: u32,
}

impl Group {
    pub fn positions(&self) -> Range<usize> {
        self.first as usize..(self.first + self.count) as usize
    }
}

/// The units of one day, derived once per day.
#[derive(Clone, Copy)]
struct Day {
    date: NaiveDate,
    start: i64,
    end: i64,
    week: NaiveDate,
    /// The day has 24 hours of 3600 seconds (no clock change): hours are plain arithmetic.
    uniform: bool,
}

impl Day {
    fn of(t: i64, ws: Weekday) -> Day {
        let date = calendar::local(t).map_or_else(|| chrono::DateTime::UNIX_EPOCH.date_naive(), |at| at.date_naive());
        let start = start_of_day(date).min(t);
        let end = date.succ_opt().map_or(t + 1, start_of_day).max(t + 1);
        Day { date, start, end, week: unit_start(date, Level::Week, ws), uniform: end - start == 86_400 }
    }

    fn hour(&self, t: i64, ws: Weekday) -> i64 {
        if self.uniform { self.start + (t - self.start) / 3600 * 3600 } else { calendar::floor(t, Level::Hour, ws) }
    }
}

/// The key of each level for one item; groups break where a key changes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Keys([i64; LEVELS]);

impl Keys {
    fn of(t: i64, day: &Day, ws: Weekday) -> Keys {
        let (y, m0) = (i64::from(day.date.year()), i64::from(day.date.month0()));
        let ordinal = |d: NaiveDate| i64::from(d.num_days_from_ce());
        Keys([
            y.div_euclid(10),
            y,
            y * 4 + m0 / 3,
            y * 12 + m0,
            ordinal(day.week),
            ordinal(day.date),
            day.hour(t, ws),
            t.div_euclid(60),
        ])
    }

    /// The coarsest level whose key differs from `prev` (`LEVELS`: none does).
    fn break_level(&self, prev: &Keys) -> usize {
        (0..LEVELS).find(|&l| self.0[l] != prev.0[l]).unwrap_or(LEVELS)
    }
}

#[derive(Default)]
pub struct Groups {
    /// The time of each position (the undated ones first).
    pub times: Vec<i64>,
    /// Positions `0..undated` have no believable time.
    pub undated: usize,
    kinds: Vec<Kind>,
    /// Kind counts of positions `0..i` at `i`.
    prefix: Vec<[u32; KINDS]>,
    /// The first position at or after `i` with a picture (`len()` for none).
    next_picture: Vec<u32>,
    levels: [Vec<Group>; LEVELS],
    pub week_start: Option<Weekday>,
}

impl Groups {
    /// Builds the hierarchy from `items` in time order: (time, kind, has a picture), the first `undated` of them
    /// without a believable time.
    pub fn build(&mut self, items: impl ExactSizeIterator<Item = (i64, Kind, bool)>, undated: usize, ws: Weekday) {
        let n = items.len();
        self.times.clear();
        self.kinds.clear();
        self.prefix.clear();
        self.next_picture.clear();
        self.prefix.reserve(n + 1);
        self.prefix.push([0; KINDS]);
        let mut pictures = Vec::with_capacity(n);
        for (t, kind, picture) in items {
            self.times.push(t);
            self.kinds.push(kind);
            let mut counts = *self.prefix.last().unwrap_or(&[0; KINDS]);
            counts[kind as usize] += 1;
            self.prefix.push(counts);
            pictures.push(picture);
        }
        self.next_picture.resize(n + 1, n as u32);
        for i in (0..n).rev() {
            self.next_picture[i] = if pictures[i] { i as u32 } else { self.next_picture[i + 1] };
        }
        self.undated = undated.min(n);
        self.week_start = Some(ws);
        for level in &mut self.levels {
            level.clear();
        }
        let mut prev: Option<Keys> = None;
        let mut day: Option<Day> = None;
        for pos in self.undated..n {
            let t = self.times[pos];
            let d = match day {
                Some(d) if t < d.end => d,
                _ => Day::of(t, ws),
            };
            day = Some(d);
            let keys = Keys::of(t, &d, ws);
            let from = prev.map_or(0, |p| keys.break_level(&p));
            for l in from..LEVELS {
                let (start, end) = period(Level::ALL[l], t, &d, &keys, ws);
                let child = self.levels.get(l + 1).map_or(0, |v| v.len() as u32);
                if l > 0
                    && let Some(parent) = self.levels[l - 1].last_mut()
                {
                    parent.children += 1;
                }
                self.levels[l].push(Group { first: pos as u32, count: 0, start, end, child, children: 0 });
            }
            for level in &mut self.levels {
                if let Some(g) = level.last_mut() {
                    g.count += 1;
                }
            }
            prev = Some(keys);
        }
    }

    pub fn len(&self) -> usize {
        self.times.len()
    }

    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    /// The positions with a believable time.
    pub fn dated(&self) -> Range<usize> {
        self.undated..self.times.len()
    }

    /// The groups of `level` in time order.
    pub fn level(&self, level: Level) -> &[Group] {
        &self.levels[level.index()]
    }

    /// The children of `g` (a group of `level`) at the next finer level.
    pub fn children(&self, level: Level, g: &Group) -> &[Group] {
        match level.finer() {
            Some(f) => &self.levels[f.index()][g.child as usize..(g.child + g.children) as usize],
            None => &[],
        }
    }

    /// The oldest and newest believable time (`None` without any).
    pub fn span(&self) -> Option<(i64, i64)> {
        let dated = self.dated();
        (!dated.is_empty()).then(|| (self.times[dated.start], self.times[dated.end - 1]))
    }

    pub fn kind(&self, pos: usize) -> Kind {
        self.kinds[pos]
    }

    /// How many items of each kind the positions `range` hold.
    pub fn kind_counts(&self, range: Range<usize>) -> [u32; KINDS] {
        let (a, b) = (self.prefix[range.start], self.prefix[range.end]);
        std::array::from_fn(|k| b[k] - a[k])
    }

    /// Up to `out.len()` positions with a picture spread over `range`, oldest first; returns how many it found.
    pub fn pictures(&self, range: Range<usize>, out: &mut [u32]) -> usize {
        let (k, len) = (out.len(), range.len());
        let mut found = 0;
        for s in 0..k {
            let at = range.start + len * s / k.max(1);
            let p = self.next_picture[at] as usize;
            if p >= range.end {
                break;
            }
            if found == 0 || p > out[found - 1] as usize {
                out[found] = p as u32;
                found += 1;
            }
        }
        found
    }

    /// The positions whose time lies in `from..to`.
    pub fn between(&self, from: i64, to: i64) -> Range<usize> {
        let dated = &self.times[self.undated..];
        let a = self.undated + dated.partition_point(|&t| t < from);
        let b = self.undated + dated.partition_point(|&t| t < to);
        a..b.max(a)
    }
}

/// The calendar period of the unit of `level` that starts with an item at `t`.
fn period(level: Level, t: i64, day: &Day, keys: &Keys, ws: Weekday) -> (i64, i64) {
    match level {
        Level::Minute => (keys.0[7] * 60, keys.0[7] * 60 + 60),
        Level::Hour => {
            let start = keys.0[6];
            let end = if day.uniform { start + 3600 } else { calendar::next(t, Level::Hour, ws) };
            (start, end.min(day.end).max(start + 1))
        }
        Level::Day => (day.start, day.end),
        _ => {
            let (a, b) = (unit_start(day.date, level, ws), unit_next(day.date, level, ws));
            let start = start_of_day(a).min(day.start);
            (start, start_of_day(b).max(day.end))
        }
    }
}

/// Puts `rows` (their times in `times`) in timeline order: the undated ones first, then the rest by time (equal
/// times keep the rows' order). Returns how many are undated.
pub fn order(times: &[i64], now: i64, rows: &mut Vec<u32>) -> usize {
    rows.clear();
    rows.extend(0..times.len() as u32);
    rows.sort_by_key(|&row| {
        let t = times[row as usize];
        (super::plausible(t, now), t)
    });
    rows.partition_point(|&row| !super::plausible(times[row as usize], now))
}
