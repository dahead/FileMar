//! The skyline of the timeline: one tower per unit of time that holds items (empty units take no room, so the skyline
//! has no gaps; a jump over empty units only leaves a narrow space), before them one tower for the items without a
//! date where there are some, each tower a stack of segments, one per item,
//! sorted by class (folders at the bottom) and then by time, in a wide tower cut into several columns side by side; the
//! towers of one unit of the next coarser unit (a year's months) form a group. A segment's height is its weight in
//! units, which the caller derives from the item (its size, a folder's entry count). Everything is flat index vectors:
//! one sort when the items or the unit change, one pass when the weights or the columns change, binary searches per
//! frame.

use super::axis_time::{Stretch, UnitSpan, When};
use super::class::StackClass;
use super::columns::{Room, Stacking};
use super::ix::{ColumnIx, Ix, PosVec, SkyPos, Span, TowerIx};
use super::pitch::Pitch;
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
    /// Its segments, column by column.
    positions: Span<SkyPos>,
    /// Its columns, side by side along the axis.
    columns: Span<ColumnIx>,
    /// Empty units lie between it and the tower before.
    pub after_jump: bool,
    /// Its unit is a time of rest (a weekend day, a night hour).
    pub rest: bool,
    /// Its position along the axis (in pixels at the placed pitch).
    pub u: f32,
}

impl Tower {
    /// What it stands for, with its units being `unit`s.
    pub(crate) fn stretch(&self, unit: TimeUnit) -> Stretch {
        match self.when {
            When::NoDate => Stretch::NoDate,
            When::At(start) => Stretch::Unit(UnitSpan { start, unit }),
        }
    }

    /// Its segments, column by column.
    pub(crate) fn positions(&self) -> Span<SkyPos> {
        self.positions
    }

    /// Its columns, side by side along the axis.
    pub(crate) fn columns(&self) -> Span<ColumnIx> {
        self.columns
    }
}

/// One column of a tower: a stack of its segments. A narrow tower is a single one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Column {
    pub tower: TowerIx,
    /// Its segments, from the bottom.
    positions: Span<SkyPos>,
    /// Its runs of one class in [`Skyline::runs`].
    runs: Span<RunIx>,
    /// The sum of its segments' weights in units.
    pub units: f32,
    /// How tall its unit is on screen, as a share of the skyline's common one (1 in a plain stack).
    pub scale: f32,
}

impl Column {
    /// Its height in common units.
    pub(crate) fn height(&self) -> f32 {
        self.units * self.scale
    }

    /// The weight of its segments on average.
    pub(crate) fn segment(&self) -> f32 {
        self.units / self.positions.len().max(1) as f32
    }

    /// Its segments, from the bottom.
    pub(crate) fn positions(&self) -> Span<SkyPos> {
        self.positions
    }
}

/// A place along the skyline that keeps to its tower while the pitch changes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LanePoint {
    tower: TowerIx,
    /// How far behind the tower's start it lies, as a share of the towers' width.
    share: f32,
}

/// The towers in one unit of the next coarser unit (a year's months), and the sum of their heights in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Group {
    pub towers: Span<TowerIx>,
    pub units: f32,
}

/// Consecutive segments of one class in a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Run {
    pub class: StackClass,
    /// Units below it in its column, and its height in units.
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
    /// Weight of each position (units) and the units below it in its column.
    weight: PosVec<f32>,
    base: PosVec<f32>,
    towers: Vec<Tower>,
    columns: Vec<Column>,
    runs: Vec<Run>,
    /// How the towers were stacked for the weights set last (`None`: not yet).
    stacked: Option<Stacked>,
    /// The groups of the next coarser unit (none for years), and the height of the tallest in units.
    groups: Groups,
    /// The height of the towers as plain stacks to fit, in units: the tallest one's, unless a few stand far above the
    /// rest.
    plain: f32,
    /// The height the sky has room for, in common units: taller columns are cut at it and marked.
    reference: f32,
    /// How far apart the towers were placed (`None`: not placed yet).
    placed: Option<Pitch>,
    /// Scratch for sorting.
    keys: Vec<(TowerIx, StackClass)>,
}

/// What the towers were stacked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stacked {
    /// Narrow towers, whatever their room: one column each.
    Plain,
    /// Wide towers, each in its own way.
    For(Room),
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

/// The column at a place along the axis.
impl Index<ColumnIx> for Skyline {
    type Output = Column;

    fn index(&self, i: ColumnIx) -> &Column {
        &self.columns[i.as_usize()]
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

    /// The units below the segment at `pos` in its column.
    pub(crate) fn base(&self, pos: SkyPos) -> f32 {
        self.base[pos]
    }

    /// The segments of column `i` with at least `units` below them.
    pub(crate) fn above(&self, i: ColumnIx, units: f32) -> Span<SkyPos> {
        let positions = self[i].positions;
        positions.from(positions.start().forward(self.base.of(positions).partition_point(|&b| b < units)))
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

    pub(crate) fn last_column(&self) -> Option<ColumnIx> {
        Span::first(self.columns.len()).last()
    }

    /// The runs of one class of `column`, from the bottom.
    pub(crate) fn runs_of(&self, column: &Column) -> &[Run] {
        &self.runs[column.runs.range()]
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

    /// The height the sky has room for, in common units: taller columns are cut at it and marked.
    pub(crate) fn reference(&self) -> f32 {
        self.reference
    }

    /// Builds the towers for `unit`: `times[row]` and `classes[row]` say where row `row` stands on the axis and in
    /// its tower. The weights are set by the next [`Skyline::weigh`], the places by the next [`Skyline::place`] and
    /// the columns by the next [`Skyline::fit`].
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
            columns: Span::default(),
            after_jump,
            rest,
            u: 0.0,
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
        self.columns.clear();
        self.runs.clear();
        (self.stacked, self.placed) = (None, None);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.order.len() == 0
    }

    /// Sets each segment's weight: `weigh(row)` gives its units. The next [`Skyline::fit`] stacks them.
    pub(crate) fn weigh(&mut self, weigh: impl Fn(Row) -> f32) {
        self.weight.set(self.order.as_slice().iter().map(|&row| weigh(row).max(0.0)));
        self.stacked = None;
        let units_of = |tower: &Tower| self.weight.of(tower.positions).iter().sum::<f32>();
        for group in &mut self.groups.list {
            group.units = self.towers[group.towers.range()].iter().map(units_of).sum();
        }
        self.groups.max = self.groups.list.iter().map(|g| g.units).fold(0.0, f32::max);
        self.plain = plain_height(self.towers.iter().map(units_of));
    }

    /// Stacks the segments for `room`. Returns the pixels per common unit of height.
    pub(crate) fn fit(&mut self, room: Room) -> f32 {
        let unit = room.unit(self.plain);
        let stacked = if room.is_wide() { Stacked::For(room) } else { Stacked::Plain };
        if self.stacked != Some(stacked) {
            self.stacked = Some(stacked);
            match stacked {
                Stacked::Plain => self.stack(self.plain, |_, _| Stacking::PLAIN),
                Stacked::For(room) => self.stack(room.sky / unit, |count, units| room.stacking(count, units, unit)),
            }
        }
        unit
    }

    /// Stacks the segments of each tower as `stacking` says for their count and their height in units together: the
    /// segments' places, the columns and their runs; `reference` common units fill the sky.
    fn stack(&mut self, reference: f32, stacking: impl Fn(usize, f32) -> Stacking) {
        self.reference = reference;
        let mut base = self.base.take();
        base.clear();
        base.resize(self.order.len(), 0.0);
        self.columns.clear();
        self.runs.clear();
        for (i, tower) in self.towers.iter_mut().enumerate() {
            let first = self.columns.len();
            let stacking = stacking(tower.positions.len(), self.weight.of(tower.positions).iter().sum());
            for positions in stacking.split(tower.positions, &self.weight) {
                let mut sum = 0.0;
                let first_run = self.runs.len();
                for pos in positions {
                    base[pos.as_usize()] = sum;
                    let (class, weight) = (self.classes[pos], self.weight[pos]);
                    let own = self.runs.len() > first_run;
                    match self.runs.last_mut() {
                        Some(r) if own && r.class == class => r.units += weight,
                        _ => self.runs.push(Run { class, base: sum, units: weight }),
                    }
                    sum += weight;
                }
                let runs = Span::new(RunIx::new(first_run), RunIx::new(self.runs.len()));
                self.columns.push(Column { tower: TowerIx::new(i), positions, runs, units: sum, scale: 1.0 });
            }
            let columns = &mut self.columns[first..];
            let scale = stacking.scale(columns.iter().map(|c| c.units).fold(0.0, f32::max), reference);
            columns.iter_mut().for_each(|column| column.scale = scale);
            tower.columns = Span::new(ColumnIx::new(first), ColumnIx::new(self.columns.len()));
        }
        self.base = PosVec::from_vec(base);
    }

    /// Places the towers `pitch` apart, those after empty units a jump farther; nothing to do for the same pitch.
    pub(crate) fn place(&mut self, pitch: Pitch) {
        if self.placed == Some(pitch) {
            return;
        }
        self.placed = Some(pitch);
        let mut u = 0.0;
        for (i, tower) in self.towers.iter_mut().enumerate() {
            if i > 0 {
                u += pitch.px() + if tower.after_jump { pitch.jump() } else { 0.0 };
            }
            tower.u = u;
        }
    }

    /// The distance between two towers in pixels (0 while they are not placed).
    pub(crate) fn pitch(&self) -> f32 {
        self.placed.map_or(0.0, Pitch::px)
    }

    /// The width of a tower in pixels.
    pub(crate) fn bar(&self) -> f32 {
        self.placed.unwrap_or(Pitch::LEAST).bar()
    }

    /// The place at lane position `u`, for finding it again at another pitch.
    pub(crate) fn lane_point(&self, u: f32) -> LanePoint {
        let tower = self.tower_after(u).and_then(TowerIx::prev).unwrap_or_default();
        LanePoint { tower, share: (u - self.tower_start(tower)) / self.bar() }
    }

    /// The lane position of `point` now.
    pub(crate) fn lane_of(&self, point: LanePoint) -> f32 {
        self.tower_start(point.tower) + point.share * self.bar()
    }

    fn tower_start(&self, i: TowerIx) -> f32 {
        self.tower(i).map_or(0.0, |tower| tower.u)
    }

    /// The length of the skyline along the axis.
    pub(crate) fn length(&self) -> f32 {
        self.towers.last().map_or(0.0, |t| t.u + self.pitch())
    }

    /// The towers that may reach into `u0..u1`.
    pub(crate) fn visible(&self, u0: f32, u1: f32) -> Span<TowerIx> {
        let first = self.towers.partition_point(|t| t.u + self.pitch() < u0);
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
        (u < self[i].u + self.pitch()).then_some(i)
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

    /// The column holding position `pos`.
    pub(crate) fn column_of(&self, pos: SkyPos) -> Option<ColumnIx> {
        let i = self.columns.partition_point(|c| c.positions.start() <= pos).checked_sub(1)?;
        self.columns[i].positions.contains(pos).then_some(ColumnIx::new(i))
    }

    /// The column of tower `i` at lane position `u`, else the nearest one.
    pub(crate) fn column_at(&self, i: TowerIx, u: f32) -> ColumnIx {
        let columns = self[i].columns;
        columns.reaching(((u - self[i].u) / self.bar() * columns.len() as f32).max(0.0) as usize)
    }

    /// The column standing in the tower `towers` after that of column `i` (before it for a negative count; the last or
    /// the first where the skyline ends before) as it does in its own.
    pub(crate) fn column_beside(&self, i: ColumnIx, towers: isize) -> ColumnIx {
        let tower = self[i].tower;
        let place = i.since(self[tower].columns.start());
        let to = Span::<TowerIx>::first(self.towers.len()).reaching(tower.as_usize().saturating_add_signed(towers));
        self[to].columns.reaching(place)
    }

    /// The segment of column `i` at height `units` above the axis (the top one for a height above it).
    pub(crate) fn segment_at(&self, i: ColumnIx, units: f32) -> Option<SkyPos> {
        let positions = self[i].positions;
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

/// The height of plain stacks to fit: the tallest tower, or three times the tallest of the lower nine tenths where a few towers
/// stand far above the rest.
fn plain_height(units: impl Iterator<Item = f32>) -> f32 {
    let mut all: Vec<f32> = units.collect();
    let Some(&max) = all.iter().max_by(|a, b| a.total_cmp(b)) else { return 1.0 };
    let k = (all.len() * 9 / 10).min(all.len() - 1);
    let (_, p90, _) = all.select_nth_unstable_by(k, |a, b| a.total_cmp(b));
    max.min((*p90 * 3.0).max(1.0)).max(1.0)
}
