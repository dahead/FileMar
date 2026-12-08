//! The skyline of the timeline: one tower per unit of time that holds items (empty units take no room, so the skyline
//! has no gaps; a jump over empty units only leaves a narrow space), before them one tower for the items without a
//! date where there are some, each tower a stack of segments, one per item,
//! sorted by class (folders at the bottom) and then by time; the towers of one unit of the next coarser unit (a year's
//! months) form a group. A segment's height is its weight in units, which the
//! caller derives from the item (its size, a folder's entry count). Everything is flat index vectors: one sort when the
//! items or the unit change, one pass when the weights change, binary searches per frame.

use super::axis_time::{Stretch, UnitSpan, When};
use super::class::StackClass;
use super::{calendar, unit::TimeUnit};
use std::ops::Range;

/// One tower: the items of one unit of time, or those without a date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tower {
    /// The start of its unit (or that it holds the items without a date).
    pub when: When,
    /// Its first item as a position in [`Skyline::order`]; the items are `first..first + count`.
    pub first: u32,
    pub count: u32,
    /// Its runs of one class in [`Skyline::runs`].
    pub runs: (u32, u32),
    /// Empty units lie between it and the tower before.
    pub after_jump: bool,
    /// Its unit is a time of rest (a weekend day, a night hour).
    pub rest: bool,
    /// Its position along the axis (in pixels at the placed pitch).
    pub u: f32,
    /// Its height in units (the sum of its segments' weights).
    pub units: f32,
}

impl Tower {
    /// What it stands for, with its units being `unit`s.
    pub(crate) fn stretch(&self, unit: TimeUnit) -> Stretch {
        match self.when {
            When::NoDate => Stretch::NoDate,
            When::At(start) => Stretch::Unit(UnitSpan { start, unit }),
        }
    }

    pub(crate) fn positions(&self) -> Range<usize> {
        self.first as usize..(self.first + self.count) as usize
    }

    pub(crate) fn run_range(&self) -> Range<usize> {
        self.runs.0 as usize..self.runs.1 as usize
    }
}

/// The towers in one unit of the next coarser unit (a year's months): `towers` is their range in
/// [`Skyline::towers`], `units` the sum of their heights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Group {
    pub towers: (u32, u32),
    pub units: f32,
}

impl Group {
    pub(crate) fn tower_range(&self) -> Range<usize> {
        self.towers.0 as usize..self.towers.1 as usize
    }
}

/// Consecutive segments of one class in a tower.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Run {
    pub class: StackClass,
    /// Units below it in its tower, and its height in units.
    pub base: f32,
    pub units: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Skyline {
    /// The rows of the shown items by tower, class and time.
    order: Vec<u32>,
    /// The time and the class of each position in `order`.
    times: Vec<When>,
    classes: Vec<StackClass>,
    /// The position in `order` of each row.
    position: Vec<u32>,
    /// Weight of each position (units) and the units below it in its tower.
    weight: Vec<f32>,
    base: Vec<f32>,
    towers: Vec<Tower>,
    runs: Vec<Run>,
    /// The groups of the next coarser unit (none for years), and the height of the tallest in units.
    groups: Groups,
    /// The height the view fits to: the tallest tower, unless a few towers stand far above the rest (those are
    /// cut at it and marked).
    reference: f32,
    pitch: f32,
    /// Scratch for sorting.
    keys: Vec<(u32, StackClass)>,
}

/// The groups of the next coarser unit and the height of the tallest, in units.
#[derive(Clone, Debug, Default)]
struct Groups {
    list: Vec<Group>,
    max: f32,
}

impl Skyline {
    /// The rows of the shown items by tower, class and time.
    pub(crate) fn order(&self) -> &[u32] {
        &self.order
    }

    /// The class of each position in [`Skyline::order`].
    pub(crate) fn classes(&self) -> &[StackClass] {
        &self.classes
    }

    /// The position in [`Skyline::order`] of each row.
    pub(crate) fn position(&self) -> &[u32] {
        &self.position
    }

    /// Weight of each position (units).
    pub(crate) fn weight(&self) -> &[f32] {
        &self.weight
    }

    /// The units below each position in its tower.
    pub(crate) fn base(&self) -> &[f32] {
        &self.base
    }

    pub(crate) fn towers(&self) -> &[Tower] {
        &self.towers
    }

    pub(crate) fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// The groups of the next coarser unit (none for years).
    pub(crate) fn groups(&self) -> &[Group] {
        &self.groups.list
    }

    /// The height of the tallest group in units.
    pub(crate) fn group_max(&self) -> f32 {
        self.groups.max
    }

    /// The height the view fits to: the tallest tower, unless a few towers stand far above the rest (those are
    /// cut at it and marked).
    pub(crate) fn reference(&self) -> f32 {
        self.reference
    }

    /// Builds the towers for `unit`: `times[row]` and `classes[row]` say where row `row` stands on the axis and in
    /// its tower. The weights are set by the next [`Skyline::weigh`] and the places by the next
    /// [`Skyline::place`].
    pub(crate) fn build(&mut self, times: &[When], classes: &[StackClass], unit: TimeUnit) {
        let n = times.len();
        self.order.clear();
        self.order.extend(0..n as u32);
        self.order.sort_by_key(|&row| times[row as usize]);
        // The unit of each row, walking in time order: calendar math only where a unit ends.
        self.keys.clear();
        self.keys.resize(n, (0, StackClass::Folder));
        self.towers.clear();
        let tower = |when, after_jump, rest| Tower {
            when,
            first: 0,
            count: 0,
            runs: (0, 0),
            after_jump,
            rest,
            u: 0.0,
            units: 0.0,
        };
        // The end of the last dated tower's unit. The items without a date come first, into a tower of their own.
        let mut end = None;
        for &row in &self.order {
            match times[row as usize] {
                When::NoDate if self.towers.is_empty() => self.towers.push(tower(When::NoDate, false, false)),
                When::NoDate => {}
                When::At(t) if end.is_none_or(|e| t >= e) => {
                    let start = calendar::floor(t, unit);
                    let after_jump = end.is_some_and(|e| start != e);
                    end = Some(calendar::next(t, unit));
                    self.towers.push(tower(When::At(start), after_jump, calendar::is_rest(start, unit)));
                }
                When::At(_) => {}
            }
            self.keys[row as usize] = (self.towers.len() as u32 - 1, classes[row as usize]);
        }
        // Stable: equal tower and class keep the time order.
        let keys = &self.keys;
        self.order.sort_by_key(|&row| keys[row as usize]);
        self.times.clear();
        self.times.extend(self.order.iter().map(|&row| times[row as usize]));
        self.classes.clear();
        self.classes.extend(self.order.iter().map(|&row| classes[row as usize]));
        self.position.clear();
        self.position.resize(n, 0);
        for (pos, &row) in self.order.iter().enumerate() {
            self.position[row as usize] = pos as u32;
        }
        let mut pos = 0u32;
        for (i, tower) in self.towers.iter_mut().enumerate() {
            tower.first = pos;
            while (pos as usize) < n && self.keys[self.order[pos as usize] as usize].0 == i as u32 {
                pos += 1;
            }
            tower.count = pos - tower.first;
        }
        self.groups.list.clear();
        if let Some(coarse) = unit.coarser() {
            let mut last = None;
            for (i, tower) in self.towers.iter().enumerate() {
                // The tower of the items without a date stands in no group.
                let Some(start) = tower.when.time() else { continue };
                let g = calendar::floor(start, coarse);
                match self.groups.list.last_mut() {
                    Some(group) if last == Some(g) => group.towers.1 = i as u32 + 1,
                    _ => self.groups.list.push(Group { towers: (i as u32, i as u32 + 1), units: 0.0 }),
                }
                last = Some(g);
            }
        }
        self.groups.max = 0.0;
        self.weight.clear();
        self.base.clear();
        self.runs.clear();
        self.pitch = 0.0;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Sets each segment's weight: `weigh(row)` gives its units. Then the runs, the towers' heights and the
    /// reference height.
    pub(crate) fn weigh(&mut self, weigh: impl Fn(u32) -> f32) {
        let n = self.order.len();
        self.weight.clear();
        self.weight.extend(self.order.iter().map(|&row| weigh(row).max(0.0)));
        self.base.clear();
        self.base.resize(n, 0.0);
        self.runs.clear();
        for tower in &mut self.towers {
            let mut sum = 0.0;
            let first_run = self.runs.len() as u32;
            for pos in tower.positions() {
                self.base[pos] = sum;
                let class = self.classes[pos];
                let own = self.runs.len() as u32 > first_run;
                match self.runs.last_mut() {
                    Some(r) if own && r.class == class => r.units += self.weight[pos],
                    _ => self.runs.push(Run { class, base: sum, units: self.weight[pos] }),
                }
                sum += self.weight[pos];
            }
            tower.units = sum;
            tower.runs = (first_run, self.runs.len() as u32);
        }
        self.reference = reference(self.towers.iter().map(|t| t.units));
        for group in &mut self.groups.list {
            group.units = self.towers[group.tower_range()].iter().map(|t| t.units).sum();
        }
        self.groups.max = self.groups.list.iter().map(|g| g.units).fold(0.0, f32::max);
    }

    /// Places the towers `pitch` apart, a jump over empty units `jump` farther; nothing to do for the same pitch.
    pub(crate) fn place(&mut self, pitch: f32, jump: f32) {
        if self.pitch == pitch {
            return;
        }
        self.pitch = pitch;
        let mut u = 0.0;
        for (i, tower) in self.towers.iter_mut().enumerate() {
            if i > 0 {
                u += pitch + if tower.after_jump { jump } else { 0.0 };
            }
            tower.u = u;
        }
    }

    pub(crate) fn pitch(&self) -> f32 {
        self.pitch
    }

    /// The length of the skyline along the axis.
    pub(crate) fn length(&self) -> f32 {
        self.towers.last().map_or(0.0, |t| t.u + self.pitch)
    }

    /// The towers that may reach into `u0..u1`.
    pub(crate) fn visible(&self, u0: f32, u1: f32) -> Range<usize> {
        let first = self.towers.partition_point(|t| t.u + self.pitch < u0);
        let last = self.towers.partition_point(|t| t.u <= u1);
        first..last.max(first)
    }

    /// The groups holding a tower of `towers`.
    pub(crate) fn groups_of(&self, towers: Range<usize>) -> Range<usize> {
        let first = self.groups.list.partition_point(|g| (g.towers.1 as usize) <= towers.start);
        let last = self.groups.list.partition_point(|g| (g.towers.0 as usize) < towers.end);
        first..last.max(first)
    }

    /// The tower whose slot covers `u`.
    pub(crate) fn tower_at(&self, u: f32) -> Option<usize> {
        let i = self.towers.partition_point(|t| t.u <= u).checked_sub(1)?;
        (u < self.towers[i].u + self.pitch).then_some(i)
    }

    /// The tower standing at `t` (the one whose unit holds that time), else the nearest one after it.
    pub(crate) fn tower_near_time(&self, t: When) -> Option<usize> {
        let i = self.towers.partition_point(|tw| tw.when <= t);
        match i.checked_sub(1) {
            Some(prev) => Some(prev),
            None => (!self.towers.is_empty()).then_some(0),
        }
    }

    /// The tower holding position `pos` of [`Skyline::order`].
    pub(crate) fn tower_of(&self, pos: usize) -> Option<usize> {
        let i = self.towers.partition_point(|t| t.first as usize <= pos).checked_sub(1)?;
        self.towers[i].positions().contains(&pos).then_some(i)
    }

    /// The segment of tower `i` at height `units` above the axis (the top one for a height above it).
    pub(crate) fn segment_at(&self, i: usize, units: f32) -> Option<usize> {
        let range = self.towers.get(i)?.positions();
        if range.is_empty() || units < 0.0 {
            return None;
        }
        let k = self.base[range.clone()].partition_point(|&b| b <= units);
        Some(range.start + k.max(1) - 1)
    }

    /// The positions `stretch` holds: those of the towers whose unit starts in its unit, or of the tower of the
    /// items without a date.
    pub(crate) fn positions_in(&self, stretch: Stretch) -> Range<usize> {
        let span = match stretch {
            // That tower comes first, where there is one.
            Stretch::NoDate => {
                return self.towers.first().filter(|t| t.when == When::NoDate).map_or(0..0, Tower::positions);
            }
            Stretch::Unit(unit) => unit.span(),
        };
        let a = self.towers.partition_point(|t| t.when < When::At(span.start));
        let b = self.towers.partition_point(|t| t.when < When::At(span.end));
        match (self.towers.get(a), b.checked_sub(1).and_then(|l| self.towers.get(l))) {
            (Some(first), Some(last)) if a < b => first.first as usize..(last.first + last.count) as usize,
            _ => 0..0,
        }
    }
}

/// The height to fit: the tallest tower, or three times the tallest of the lower nine tenths where a few towers
/// stand far above the rest.
fn reference(units: impl Iterator<Item = f32>) -> f32 {
    let mut all: Vec<f32> = units.collect();
    let Some(&max) = all.iter().max_by(|a, b| a.total_cmp(b)) else { return 1.0 };
    let k = (all.len() * 9 / 10).min(all.len() - 1);
    let (_, p90, _) = all.select_nth_unstable_by(k, |a, b| a.total_cmp(b));
    max.min((*p90 * 3.0).max(1.0)).max(1.0)
}
