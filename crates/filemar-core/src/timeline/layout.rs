//! The timeline's layout for one zoom value (pixels per second): a row of blocks along the axis — clusters, file
//! columns and the gaps between them — in time order, the undated bucket before them and "today" after them.
//!
//! Every group of the calendar hierarchy picks, independently of its neighbors, the finest form that fits the room
//! its period would take on a linear axis (its budget): its files, else its children, else one cluster. A group
//! keeps a finer form until its budget falls clearly below the need (hysteresis), so nothing flickers at a
//! threshold. Files stand in columns of up to `lanes` items; items closer in time than one column share it, a full
//! slot spreads over a few more columns and counts the rest as "+N" (all of it once unfolded). Empty time between
//! two blocks is linear up to the width of a gap marker and cut down to it beyond, so no stretch of nothing is
//! wider than a marker. Time maps to position piecewise linearly over the blocks, and back, for hit tests, axis
//! labels and the overview.

use super::groups::Groups;
use super::{LEVELS, Level};
use std::collections::HashSet;
use std::ops::Range;

/// Sizes along the axis (pixels), and what a column holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Room of one file column (card plus spacing).
    pub pitch: f32,
    /// Files one column holds across the axis.
    pub lanes: u32,
    /// Room of a cluster: its least, and its most while its budget grows.
    pub cluster: f32,
    pub cluster_max: f32,
    /// The widest stretch of empty time (a gap marker).
    pub gap: f32,
    /// Columns a full time slot spreads over beyond its first before the rest counts as "+N".
    pub spread: u32,
    /// Room between the undated bucket and the first dated block.
    pub undated_gap: f32,
}

/// The time of the undated bucket's blocks.
pub const UNDATED: i64 = i64::MIN;
/// A finer form is kept until the budget falls below this share of its need.
const KEEP: f64 = 0.8;
/// Halvings of a zoom search.
const SEARCH_STEPS: usize = 28;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlockKind {
    /// A group shown as one card.
    Cluster { level: Level, group: u32 },
    /// A column of files across the axis: the first `shown` positions stand in its lanes, the rest count as "+N".
    Column { shown: u32 },
    /// Empty time between two blocks; `marker`: cut down to a gap marker, which names its length.
    Gap { marker: bool },
    /// The present, after the newest item.
    Today,
}

/// One block: positions `first..first + count`, times `t0..=t1` (first and last item), room `x0..x1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub first: u32,
    pub count: u32,
    pub t0: i64,
    pub t1: i64,
    pub x0: f32,
    pub x1: f32,
}

impl Block {
    pub fn positions(&self) -> Range<usize> {
        self.first as usize..(self.first + self.count) as usize
    }

    pub fn is_gap(&self) -> bool {
        matches!(self.kind, BlockKind::Gap { .. })
    }

    /// Items counted as "+N" in a column.
    pub fn hidden(&self) -> u32 {
        match self.kind {
            BlockKind::Column { shown } => self.count - shown,
            _ => 0,
        }
    }
}

/// The form a group shows in.
const CLUSTER: u8 = 0;
const CHILDREN: u8 = 1;
const FILES: u8 = 2;

#[derive(Default)]
pub struct Layout {
    pub blocks: Vec<Block>,
    /// Blocks before this one are the undated bucket.
    pub dated_from: usize,
    /// Room of all blocks.
    pub length: f32,
    /// Changes whenever blocks appear or vanish or items move between them: a regrouping to animate.
    pub shape: u64,
    /// The form each group showed in last (hysteresis), per level.
    forms: [Vec<u8>; LEVELS],
    /// Slots (by their first position) whose columns show every item.
    pub unfolded: HashSet<u32>,
    scratch: Vec<Block>,
}

impl Layout {
    /// Forgets the forms and unfolded slots (the groups were built anew).
    pub fn reset(&mut self, g: &Groups) {
        for (forms, level) in self.forms.iter_mut().zip(Level::ALL) {
            forms.clear();
            forms.resize(g.level(level).len(), CLUSTER);
        }
        self.unfolded.clear();
        self.blocks.clear();
        self.length = 0.0;
    }

    /// Lays the items out at `zoom` (pixels per second); `today` gets a block after the newest item.
    pub fn build(&mut self, g: &Groups, zoom: f64, p: &Params, today: Option<i64>) {
        let mut blocks = std::mem::take(&mut self.blocks);
        blocks.clear();
        let mut b = Builder::new(g, zoom, p, &self.unfolded, &mut blocks);
        b.forms = Some(&mut self.forms);
        b.undated();
        let dated_from = b.out.len();
        b.dated(i64::MIN, i64::MAX);
        if let Some(now) = today
            && let Some((_, last)) = g.span()
            && now > last
        {
            b.push(BlockKind::Today, g.len() as u32, 0, now, now, p.gap);
        }
        (self.length, self.shape, self.dated_from) = (b.x, b.hash, dated_from);
        self.blocks = blocks;
    }

    /// The largest zoom in `lo..=hi` at which every block fits into `room`.
    pub fn fit_zoom(&mut self, g: &Groups, p: &Params, room: f32, lo: f64, hi: f64) -> f64 {
        self.search(lo, hi, |l, z| {
            let mut b = Builder::new(g, z, p, &l.unfolded, &mut l.scratch);
            b.limit = room;
            b.undated();
            b.dated(i64::MIN, i64::MAX);
            b.x <= room
        })
    }

    /// The largest zoom in `zooms` (least, most) at which the items of `from..=to` fit into `room`.
    pub fn range_zoom(&mut self, g: &Groups, p: &Params, (from, to): (i64, i64), room: f32, zooms: (f64, f64)) -> f64 {
        self.search(zooms.0, zooms.1, |l, z| {
            let mut b = Builder::new(g, z, p, &l.unfolded, &mut l.scratch);
            b.dated(from, to.saturating_add(1));
            let blocks = &*b.out;
            let first = blocks.iter().find(|bl| !bl.is_gap() && bl.t1 >= from);
            let last = blocks.iter().rev().find(|bl| !bl.is_gap() && bl.t0 <= to);
            match (first, last) {
                (Some(a), Some(z)) => z.x1 - a.x0 <= room,
                _ => true,
            }
        })
    }

    /// Binary search on a logarithmic scale for the largest zoom where `fits` holds.
    fn search(&mut self, lo: f64, hi: f64, mut fits: impl FnMut(&mut Layout, f64) -> bool) -> f64 {
        if fits(self, hi) {
            return hi;
        }
        let (mut a, mut b) = (lo.max(f64::MIN_POSITIVE).ln(), hi.ln());
        for _ in 0..SEARCH_STEPS {
            let mid = (a + b) / 2.0;
            if fits(self, mid.exp()) { a = mid } else { b = mid }
        }
        a.exp()
    }

    /// The dated blocks.
    fn dated(&self) -> &[Block] {
        &self.blocks[self.dated_from..]
    }

    /// The position along the axis of time `t`.
    pub fn x_of(&self, t: i64) -> f32 {
        let dated = self.dated();
        let i = dated.partition_point(|b| b.t1 < t);
        let Some(b) = dated.get(i) else { return dated.last().map_or(self.length, |b| b.x1) };
        if t <= b.t0 || b.t1 == b.t0 {
            return b.x0;
        }
        b.x0 + (b.x1 - b.x0) * ((t - b.t0) as f64 / (b.t1 - b.t0) as f64) as f32
    }

    /// The time at position `x` along the axis (the undated bucket counts as the oldest time).
    pub fn time_at(&self, x: f32) -> i64 {
        let dated = self.dated();
        let i = dated.partition_point(|b| b.x1 <= x);
        let Some(b) = dated.get(i) else { return dated.last().map_or(0, |b| b.t1) };
        if x <= b.x0 || b.t1 == b.t0 || b.x1 <= b.x0 {
            return b.t0;
        }
        b.t0 + (f64::from((x - b.x0) / (b.x1 - b.x0)) * (b.t1 - b.t0) as f64).round() as i64
    }

    /// The block covering position `x`.
    pub fn block_at(&self, x: f32) -> Option<usize> {
        let i = self.blocks.partition_point(|b| b.x1 <= x);
        self.blocks.get(i).filter(|b| x >= b.x0).map(|_| i)
    }

    /// The block holding position `pos` of the time order.
    pub fn block_of(&self, pos: usize) -> Option<usize> {
        let i = self.blocks.partition_point(|b| (b.first + b.count) as usize <= pos);
        self.blocks.get(i).filter(|b| b.positions().contains(&pos)).map(|_| i)
    }

    /// The blocks reaching into `x0..x1`.
    pub fn visible(&self, x0: f32, x1: f32) -> Range<usize> {
        let a = self.blocks.partition_point(|b| b.x1 < x0);
        let b = self.blocks.partition_point(|b| b.x0 <= x1);
        a..b.max(a)
    }
}

/// One layout pass.
struct Builder<'a> {
    g: &'a Groups,
    zoom: f64,
    p: &'a Params,
    unfolded: &'a HashSet<u32>,
    out: &'a mut Vec<Block>,
    /// The forms of the main layout (with hysteresis); searches decide without them.
    forms: Option<&'a mut [Vec<u8>; LEVELS]>,
    x: f32,
    /// A search stops once the blocks pass this room.
    limit: f32,
    hash: u64,
    /// The last time of the last dated block, for the gap before the next one.
    last: Option<i64>,
}

impl<'a> Builder<'a> {
    fn new(g: &'a Groups, zoom: f64, p: &'a Params, unfolded: &'a HashSet<u32>, out: &'a mut Vec<Block>) -> Self {
        out.clear();
        Builder { g, zoom, p, unfolded, out, forms: None, x: 0.0, limit: f32::INFINITY, hash: 0, last: None }
    }

    fn full(&self) -> bool {
        self.x > self.limit
    }

    /// Appends a block of room `w`, after the gap from the block before (dated blocks only).
    fn push(&mut self, kind: BlockKind, first: u32, count: u32, t0: i64, t1: i64, w: f32) {
        if t0 != UNDATED
            && let Some(prev) = self.last
        {
            let linear = (t0 - prev).max(0) as f64 * self.zoom;
            let marker = linear > f64::from(self.p.gap);
            let w = if marker { self.p.gap } else { linear as f32 };
            self.out.push(Block {
                kind: BlockKind::Gap { marker },
                first,
                count: 0,
                t0: prev,
                t1: t0,
                x0: self.x,
                x1: self.x + w,
            });
            self.x += w;
        }
        self.out.push(Block { kind, first, count, t0, t1, x0: self.x, x1: self.x + w });
        self.x += w;
        if t0 != UNDATED {
            self.last = Some(t1);
        }
        let tag = match kind {
            BlockKind::Cluster { level, .. } => level as u64 + 1,
            BlockKind::Column { shown } => 16 + u64::from(shown),
            _ => 0,
        };
        for v in [tag, u64::from(first), u64::from(count)] {
            self.hash = (self.hash.rotate_left(7) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    }

    /// The undated bucket: full columns, the last one counting the rest unless unfolded.
    fn undated(&mut self) {
        let n = self.g.undated as u32;
        if n == 0 {
            return;
        }
        let lanes = self.p.lanes.max(1);
        let all = self.unfolded.contains(&0);
        let mut first = 0;
        let mut columns = 0;
        while first < n {
            let last_column = !all && columns == self.p.spread;
            let count = if last_column { n - first } else { lanes.min(n - first) };
            let shown = count.min(lanes);
            self.push(BlockKind::Column { shown }, first, count, UNDATED, UNDATED, self.p.pitch);
            first += count;
            columns += 1;
        }
        self.x += self.p.undated_gap;
    }

    /// The dated items whose groups reach into `from..to`.
    fn dated(&mut self, from: i64, to: i64) {
        let g = self.g;
        for (i, grp) in g.level(Level::Decade).iter().enumerate() {
            if grp.end > from && grp.start < to {
                self.group(Level::Decade, i, from, to);
            }
            if self.full() {
                return;
            }
        }
    }

    /// Group `i` of `level` in the form that fits its budget.
    fn group(&mut self, mut level: Level, mut i: usize, from: i64, to: i64) {
        // A group with a single child says less than the child: the child stands for it.
        loop {
            let grp = self.g.level(level)[i];
            match level.finer() {
                Some(finer) if grp.children == 1 => (level, i) = (finer, grp.child as usize),
                _ => break,
            }
        }
        let grp = self.g.level(level)[i];
        let budget = (grp.end - grp.start) as f64 * self.zoom;
        let lanes = self.p.lanes.max(1);
        let mut columns = grp.count.div_ceil(lanes);
        if level.finer().is_none() {
            columns = columns.min(self.p.spread + 1);
        }
        let files_need = f64::from(columns) * f64::from(self.p.pitch);
        let children_need = f64::from(grp.children) * f64::from(self.p.cluster);
        let before = self.forms.as_ref().map_or(CLUSTER, |f| f[level.index()][i]);
        let keep = |form: u8| if before >= form { KEEP } else { 1.0 };
        let form = if budget >= files_need * keep(FILES) {
            FILES
        } else if level.finer().is_some() && budget >= children_need * keep(CHILDREN) {
            CHILDREN
        } else {
            CLUSTER
        };
        if let Some(forms) = self.forms.as_mut() {
            forms[level.index()][i] = form;
        }
        match form {
            FILES => self.files(grp.positions()),
            CHILDREN => {
                let finer = level.finer().unwrap_or(level);
                for c in grp.child as usize..(grp.child + grp.children) as usize {
                    let child = self.g.level(finer)[c];
                    if child.end > from && child.start < to {
                        self.group(finer, c, from, to);
                    }
                    if self.full() {
                        return;
                    }
                }
            }
            _ => {
                let w = (budget as f32).clamp(self.p.cluster, self.p.cluster_max);
                let r = grp.positions();
                let (t0, t1) = (self.g.times[r.start], self.g.times[r.end - 1]);
                self.push(BlockKind::Cluster { level, group: i as u32 }, grp.first, grp.count, t0, t1, w);
            }
        }
    }

    /// The items of `range` as columns.
    fn files(&mut self, range: Range<usize>) {
        let lanes = self.p.lanes.max(1);
        let slot_seconds = f64::from(self.p.pitch) / self.zoom.max(f64::MIN_POSITIVE);
        let g = self.g;
        let times = &g.times;
        // The open column: first position, count, shown; its slot: first time and position, extra columns.
        let mut col: Option<(u32, u32, u32)> = None;
        let (mut slot_t, mut slot_pos, mut extra) = (0i64, 0u32, 0u32);
        for pos in range {
            let t = times[pos];
            let new_slot = col.is_none() || (t - slot_t) as f64 >= slot_seconds;
            match col.as_mut() {
                Some(c) if !new_slot && c.2 < lanes => (c.1, c.2) = (c.1 + 1, c.2 + 1),
                Some(c) if !new_slot && extra >= self.p.spread && !self.unfolded.contains(&slot_pos) => c.1 += 1,
                _ => {
                    if let Some((first, count, shown)) = col.take() {
                        self.close(first, count, shown);
                    }
                    if new_slot {
                        (slot_t, slot_pos, extra) = (t, pos as u32, 0);
                    } else {
                        extra += 1;
                    }
                    col = Some((pos as u32, 1, 1));
                }
            }
        }
        if let Some((first, count, shown)) = col {
            self.close(first, count, shown);
        }
    }

    fn close(&mut self, first: u32, count: u32, shown: u32) {
        let t0 = self.g.times[first as usize];
        let t1 = self.g.times[(first + count) as usize - 1];
        self.push(BlockKind::Column { shown }, first, count, t0, t1, self.p.pitch);
    }
}
