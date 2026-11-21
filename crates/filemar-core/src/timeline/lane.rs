//! The cards on the time lane: the shown items in time order, each at the position of its time (`x = (t - first) *
//! scale`), and the entries the lane draws. A card that would overlap the card before it joins that card's entry,
//! so an entry is one card or a stack of the items within one card's width. Everything is flat index vectors: one
//! sort when the items change, one pass when the scale or the card size changes, binary searches per frame.

use std::ops::Range;

/// One card or stack on the lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// Its first item as a position in [`Lane::order`]; the items are `first..first + count`.
    pub first: u32,
    pub count: u32,
    /// Left edge on the lane (the position of its first item's time).
    pub x: f32,
}

impl Entry {
    pub fn positions(&self) -> Range<usize> {
        self.first as usize..(self.first + self.count) as usize
    }

    pub fn is_stack(&self) -> bool {
        self.count > 1
    }
}

/// How the lane is laid out: pixels per second, and the width a card takes with the gap to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub per_second: f64,
    pub card: f32,
    pub gap: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Lane {
    /// The rows of the shown items, oldest first (equal times keep the rows' order).
    pub order: Vec<u32>,
    /// The time of each position in `order`.
    pub times: Vec<i64>,
    /// The position in `order` of each row.
    pub position: Vec<u32>,
    pub entries: Vec<Entry>,
    scale: Option<Scale>,
}

impl Lane {
    /// Puts the rows in time order: `times[row]` is the time of row `row`. The entries are placed again by the next
    /// [`Lane::place`].
    pub fn sort(&mut self, times: &[i64]) {
        self.order.clear();
        self.order.extend(0..times.len() as u32);
        self.order.sort_by_key(|&row| times[row as usize]);
        self.times.clear();
        self.times.extend(self.order.iter().map(|&row| times[row as usize]));
        self.position.clear();
        self.position.resize(times.len(), 0);
        for (pos, &row) in self.order.iter().enumerate() {
            self.position[row as usize] = pos as u32;
        }
        self.entries.clear();
        self.scale = None;
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The oldest and the newest time (0 for an empty lane).
    pub fn span(&self) -> (i64, i64) {
        (self.times.first().copied().unwrap_or(0), self.times.last().copied().unwrap_or(0))
    }

    /// The lane position of time `t`.
    pub fn x_of(&self, t: i64, per_second: f64) -> f32 {
        ((t - self.span().0) as f64 * per_second) as f32
    }

    /// The time at lane position `x`.
    pub fn time_at(&self, x: f32, per_second: f64) -> i64 {
        self.span().0 + (f64::from(x) / per_second.max(f64::MIN_POSITIVE)).round() as i64
    }

    /// Places the entries for `scale`; returns whether they changed (nothing to do for the same scale).
    pub fn place(&mut self, scale: Scale) -> bool {
        if self.scale == Some(scale) {
            return false;
        }
        self.scale = Some(scale);
        self.entries.clear();
        let pitch = scale.card + scale.gap;
        for pos in 0..self.times.len() {
            let x = self.x_of(self.times[pos], scale.per_second);
            match self.entries.last_mut() {
                Some(e) if x < e.x + pitch => e.count += 1,
                _ => self.entries.push(Entry { first: pos as u32, count: 1, x }),
            }
        }
        true
    }

    /// The width of the lane with its last card.
    pub fn width(&self) -> f32 {
        let card = self.scale.map_or(0.0, |s| s.card);
        self.entries.last().map_or(0.0, |e| e.x + card)
    }

    /// The entries that may reach into the lane positions `x0..x1`.
    pub fn visible(&self, x0: f32, x1: f32) -> Range<usize> {
        let card = self.scale.map_or(0.0, |s| s.card);
        let first = self.entries.partition_point(|e| e.x + card < x0);
        let last = self.entries.partition_point(|e| e.x <= x1);
        first..last.max(first)
    }

    /// The entry whose card covers lane position `x`.
    pub fn entry_at(&self, x: f32) -> Option<usize> {
        let card = self.scale.map_or(0.0, |s| s.card);
        let i = self.entries.partition_point(|e| e.x <= x).checked_sub(1)?;
        (x < self.entries[i].x + card).then_some(i)
    }

    /// The entry holding the item at position `pos` of [`Lane::order`].
    pub fn entry_of(&self, pos: usize) -> Option<usize> {
        let i = self.entries.partition_point(|e| e.first as usize <= pos).checked_sub(1)?;
        self.entries[i].positions().contains(&pos).then_some(i)
    }

    /// The positions in [`Lane::order`] whose time lies in `from..to`.
    pub fn between(&self, from: i64, to: i64) -> Range<usize> {
        let a = self.times.partition_point(|&t| t < from);
        let b = self.times.partition_point(|&t| t < to);
        a..b.max(a)
    }
}
