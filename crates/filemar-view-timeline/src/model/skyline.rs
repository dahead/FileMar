//! The skyline of the timeline: one tower per unit of time that holds items (empty units take no room, so the skyline
//! has no gaps; a jump over empty units only leaves a narrow space), before them one tower for the items without a
//! date where there are some, each tower a stack of segments, one per item,
//! sorted by class (folders at the bottom) and then by time; the towers of one unit of the next coarser unit (a year's
//! months) form a group. A segment's height is its weight in units, which the
//! caller derives from the item (its size, a folder's entry count). Everything is flat index vectors: one sort when the
//! items or the unit change, one pass when the weights change, binary searches per frame.

use super::axis_time::{Stretch, UnitSpan, When};
use super::class::StackClass;
use super::ix::{Ix, PosVec, SkyPos, Span, TowerIx};
use super::{calendar, unit::TimeUnit};
use filemar_fs::listing::Row;
use std::ops::Index;

/// The place of a run in [`Skyline::runs`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct RunIx(u32);

impl Ix for RunIx {
    fn new(i: usize) -> Self {
        RunIx(i as u32)
    }

    fn as_usize(self) -> usize {
        self.0 as usize
    }
}

/// One tower: the items of one unit of time, or those without a date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tower {
    /// The start of its unit (or that it holds the items without a date).
    pub when: When,
    /// Its segments, from the bottom.
    positions: Span<SkyPos>,
    /// Its runs of one class in [`Skyline::runs`].
    runs: Span<RunIx>,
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

    /// Its segments, from the bottom.
    pub(crate) fn positions(&self) -> Span<SkyPos> {
        self.positions
    }
}

/// The towers in one unit of the next coarser unit (a year's months), and the sum of their heights in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Group {
    pub towers: Span<TowerIx>,
    pub units: f32,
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
    /// The rows of the shown items by tower, class and time: the row of each position.
    order: PosVec<Row>,
    /// The class of each position.
    classes: PosVec<StackClass>,
    /// The position of each row.
    position: Vec<SkyPos>,
    /// Weight of each position (units) and the units below it in its tower.
    weight: PosVec<f32>,
    base: PosVec<f32>,
    towers: Vec<Tower>,
    runs: Vec<Run>,
    /// The groups of the next coarser unit (none for years), and the height of the tallest in units.
    groups: Groups,
    /// The height the view fits to: the tallest tower, unless a few towers stand far above the rest (those are
    /// cut at it and marked).
    reference: f32,
    pitch: f32,
    /// Scratch for sorting.
    keys: Vec<(TowerIx, StackClass)>,
}

/// The groups of the next coarser unit and the height of the tallest, in units.
#[derive(Clone, Debug, Default)]
struct Groups {
    list: Vec<Group>,
    max: f32,
}

/// The tower at a place along the axis.
impl Index<TowerIx> for Skyline {
    type Output = Tower;

    fn index(&self, i: TowerIx) -> &Tower {
        &self.towers[i.as_usize()]
    }
}

impl Skyline {
    /// The rows of the shown items in the skyline's order: by tower, class and time.
    pub(crate) fn rows(&self) -> &[Row] {
        self.order.as_slice()
    }

    /// The row of the item at `pos`.
    pub(crate) fn row_at(&self, pos: SkyPos) -> Option<Row> {
        self.order.get(pos).copied()
    }

    /// The position of the item shown in `row`.
    pub(crate) fn pos_of_row(&self, row: Row) -> Option<SkyPos> {
        self.position.get(row.as_usize()).copied()
    }

    pub(crate) fn class(&self, pos: SkyPos) -> StackClass {
        self.classes[pos]
    }

    /// The weight of the segment at `pos` (units).
    pub(crate) fn weight(&self, pos: SkyPos) -> f32 {
        self.weight[pos]
    }

    /// The units below the segment at `pos` in its tower.
    pub(crate) fn base(&self, pos: SkyPos) -> f32 {
        self.base[pos]
    }

    /// The first of `positions` (those of one tower) with at least `units` below it; their end where there is
    /// none.
    pub(crate) fn first_above(&self, positions: Span<SkyPos>, units: f32) -> SkyPos {
        positions.start().forward(self.base.of(positions).partition_point(|&b| b < units))
    }

    /// The towers, oldest first.
    pub(crate) fn towers(&self) -> &[Tower] {
        &self.towers
    }

    pub(crate) fn tower(&self, i: TowerIx) -> Option<&Tower> {
        self.towers.get(i.as_usize())
    }

    pub(crate) fn last_tower(&self) -> Option<TowerIx> {
        Span::first(self.towers.len()).last()
    }

    /// The runs of one class of `tower`, from the bottom.
    pub(crate) fn runs_of(&self, tower: &Tower) -> &[Run] {
        &self.runs[tower.runs.range()]
    }

    /// The towers of `group`.
    pub(crate) fn towers_of(&self, group: &Group) -> &[Tower] {
        &self.towers[group.towers.range()]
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
        let mut order = self.order.take();
        order.clear();
        order.extend((0..n).map(Row::new));
        order.sort_by_key(|row| times[row.as_usize()]);
        // The unit of each row, walking in time order: calendar math only where a unit ends.
        self.keys.clear();
        self.keys.resize(n, (TowerIx::default(), StackClass::Folder));
        self.towers.clear();
        let tower = |when, after_jump, rest| Tower {
            when,
            positions: Span::default(),
            runs: Span::default(),
            after_jump,
            rest,
            u: 0.0,
            units: 0.0,
        };
        // The end of the last dated tower's unit. The items without a date come first, into a tower of their own.
        let mut end = None;
        for &row in &order {
            match times[row.as_usize()] {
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
            self.keys[row.as_usize()] = (TowerIx::new(self.towers.len() - 1), classes[row.as_usize()]);
        }
        // Stable: equal tower and class keep the time order.
        let keys = &self.keys;
        order.sort_by_key(|row| keys[row.as_usize()]);
        self.classes.set(order.iter().map(|row| classes[row.as_usize()]));
        self.position.clear();
        self.position.resize(n, SkyPos::default());
        for (pos, row) in order.iter().enumerate() {
            self.position[row.as_usize()] = SkyPos::new(pos);
        }
        let mut pos = 0;
        for (i, tower) in self.towers.iter_mut().enumerate() {
            let first = pos;
            while pos < n && self.keys[order[pos].as_usize()].0 == TowerIx::new(i) {
                pos += 1;
            }
            tower.positions = Span::new(SkyPos::new(first), SkyPos::new(pos));
        }
        self.order = PosVec::from_vec(order);
        self.groups.list.clear();
        if let Some(coarse) = unit.coarser() {
            let mut last = None;
            for (i, tower) in self.towers.iter().enumerate() {
                // The tower of the items without a date stands in no group.
                let Some(start) = tower.when.time() else { continue };
                let g = calendar::floor(start, coarse);
                let (i, after) = (TowerIx::new(i), TowerIx::new(i + 1));
                match self.groups.list.last_mut() {
                    Some(group) if last == Some(g) => group.towers = Span::new(group.towers.start(), after),
                    _ => self.groups.list.push(Group { towers: Span::new(i, after), units: 0.0 }),
                }
                last = Some(g);
            }
        }
        self.groups.max = 0.0;
        self.weight.set([]);
        self.base.set([]);
        self.runs.clear();
        self.pitch = 0.0;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.order.len() == 0
    }

    /// Sets each segment's weight: `weigh(row)` gives its units. Then the runs, the towers' heights and the
    /// reference height.
    pub(crate) fn weigh(&mut self, weigh: impl Fn(Row) -> f32) {
        self.weight.set(self.order.as_slice().iter().map(|&row| weigh(row).max(0.0)));
        let mut base = self.base.take();
        base.clear();
        base.resize(self.order.len(), 0.0);
        self.runs.clear();
        for tower in &mut self.towers {
            let mut sum = 0.0;
            let first_run = self.runs.len();
            for pos in tower.positions {
                base[pos.as_usize()] = sum;
                let (class, weight) = (self.classes[pos], self.weight[pos]);
                let own = self.runs.len() > first_run;
                match self.runs.last_mut() {
                    Some(r) if own && r.class == class => r.units += weight,
                    _ => self.runs.push(Run { class, base: sum, units: weight }),
                }
                sum += weight;
            }
            tower.units = sum;
            tower.runs = Span::new(RunIx::new(first_run), RunIx::new(self.runs.len()));
        }
        self.base = PosVec::from_vec(base);
        self.reference = reference(self.towers.iter().map(|t| t.units));
        for group in &mut self.groups.list {
            group.units = self.towers[group.towers.range()].iter().map(|t| t.units).sum();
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
    pub(crate) fn visible(&self, u0: f32, u1: f32) -> Span<TowerIx> {
        let first = self.towers.partition_point(|t| t.u + self.pitch < u0);
        let last = self.towers.partition_point(|t| t.u <= u1);
        Span::new(TowerIx::new(first), TowerIx::new(last))
    }

    /// The groups holding a tower of `towers`.
    pub(crate) fn groups_of(&self, towers: Span<TowerIx>) -> &[Group] {
        let first = self.groups.list.partition_point(|g| g.towers.end() <= towers.start());
        let last = self.groups.list.partition_point(|g| g.towers.start() < towers.end());
        &self.groups.list[first..last.max(first)]
    }

    /// The tower whose slot covers `u`.
    pub(crate) fn tower_at(&self, u: f32) -> Option<TowerIx> {
        let i = self.tower_after(u)?.prev()?;
        (u < self[i].u + self.pitch).then_some(i)
    }

    /// The first tower standing after `u` (the place after the last tower where none does); `None` without
    /// towers.
    pub(crate) fn tower_after(&self, u: f32) -> Option<TowerIx> {
        (!self.towers.is_empty()).then(|| TowerIx::new(self.towers.partition_point(|t| t.u <= u)))
    }

    /// The tower whose slot covers `u`, else the nearest one after it, else the last.
    pub(crate) fn tower_near(&self, u: f32) -> Option<TowerIx> {
        self.tower_at(u).or_else(|| Some(self.tower_after(u)?.min(self.last_tower()?)))
    }

    /// The tower standing at `t` (the one whose unit holds that time), else the nearest one after it.
    pub(crate) fn tower_near_time(&self, t: When) -> Option<TowerIx> {
        let i = self.towers.partition_point(|tw| tw.when <= t);
        (!self.towers.is_empty()).then(|| TowerIx::new(i.saturating_sub(1)))
    }

    /// The towers standing just before and at or after `t` on the axis.
    pub(crate) fn around_time(&self, t: When) -> (Option<&Tower>, Option<&Tower>) {
        let i = self.towers.partition_point(|tw| tw.when < t);
        (i.checked_sub(1).map(|k| &self.towers[k]), self.towers.get(i))
    }

    /// The tower holding position `pos`.
    pub(crate) fn tower_of(&self, pos: SkyPos) -> Option<TowerIx> {
        let i = self.towers.partition_point(|t| t.positions.start() <= pos).checked_sub(1)?;
        self.towers[i].positions.contains(pos).then_some(TowerIx::new(i))
    }

    /// The segment of tower `i` at height `units` above the axis (the top one for a height above it).
    pub(crate) fn segment_at(&self, i: TowerIx, units: f32) -> Option<SkyPos> {
        let positions = self.tower(i)?.positions;
        if positions.is_empty() || units < 0.0 {
            return None;
        }
        let k = self.base.of(positions).partition_point(|&b| b <= units);
        Some(positions.start().forward(k.max(1) - 1))
    }

    /// The positions `stretch` holds: those of the towers whose unit starts in its unit, or of the tower of the
    /// items without a date.
    pub(crate) fn positions_in(&self, stretch: Stretch) -> Span<SkyPos> {
        let span = match stretch {
            // That tower comes first, where there is one.
            Stretch::NoDate => {
                return self
                    .towers
                    .first()
                    .filter(|t| t.when == When::NoDate)
                    .map_or(Span::default(), Tower::positions);
            }
            Stretch::Unit(unit) => unit.span(),
        };
        let a = self.towers.partition_point(|t| t.when < When::At(span.start));
        let b = self.towers.partition_point(|t| t.when < When::At(span.end));
        match (self.towers.get(a), b.checked_sub(1).and_then(|l| self.towers.get(l))) {
            (Some(first), Some(last)) if a < b => Span::new(first.positions.start(), last.positions.end()),
            _ => Span::default(),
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
