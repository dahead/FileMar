//! The groups of the shown order ("Group by") as the layouts need them: where each group starts
//! ([`GroupStarts`]), and for the layouts that wrap their items the lines or columns that lie before each group
//! ([`GridGroups`], [`ListGroups`]). A group starts a new line (grid) or a new block of columns (list); a row's
//! place follows from its group's first row and the lines before it, so there is no state per item.

use filemar_fs::listing::{Row, Rows};
use std::sync::Arc;

/// A group of the shown order, counted from the first in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupIx(u32);

impl GroupIx {
    /// The group at `position` of the display order.
    pub const fn new(position: usize) -> GroupIx {
        GroupIx(position as u32)
    }

    /// How many groups come before this one.
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

/// The first row of each group of the shown order, in display order (none: the order is not grouped).
#[derive(Clone, Debug, Default)]
pub struct GroupStarts(Arc<[Row]>);

impl GroupStarts {
    /// The groups starting at `starts` (ascending, the first at the first row).
    pub fn new(starts: impl IntoIterator<Item = Row>) -> GroupStarts {
        GroupStarts(starts.into_iter().collect())
    }

    /// No groups: the order is not grouped.
    pub fn none() -> GroupStarts {
        GroupStarts::default()
    }

    /// Whether the order is not grouped.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many groups there are.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The group that contains `row` (`None`: not grouped).
    pub fn group_of(&self, row: Row) -> Option<GroupIx> {
        self.0.partition_point(|&first| first <= row).checked_sub(1).map(GroupIx::new)
    }

    /// The first row of group `g`.
    pub fn start(&self, g: GroupIx) -> Row {
        self.0[g.as_usize()]
    }

    /// The first row of `row`'s group (the first row of all when not grouped).
    pub fn start_of(&self, row: Row) -> Row {
        self.group_of(row).map_or(Row::FIRST, |g| self.start(g))
    }

    /// The rows of group `g` in an order of `n` rows.
    pub fn rows(&self, g: GroupIx, n: usize) -> Rows {
        let end = Row::new(n);
        let next = self.0.get(g.as_usize() + 1).copied().unwrap_or(end);
        Rows::new(self.start(g).min(end), next.min(end))
    }
}

/// The groups of a grid, whose lines hold a fixed number of cells: the lines before each group.
#[derive(Clone, Debug, Default)]
pub struct GridGroups(pub(super) Wrapped);

impl GridGroups {
    /// The groups at `starts` in lines of `cols` cells.
    pub fn new(starts: GroupStarts, cols: usize) -> GridGroups {
        GridGroups(Wrapped::new(starts, cols))
    }
}

/// The groups of the list view, whose columns hold a fixed number of rows: the columns before each group.
#[derive(Clone, Debug, Default)]
pub struct ListGroups(pub(super) Wrapped);

impl ListGroups {
    /// The groups at `starts` in columns of `rows` rows.
    pub fn new(starts: GroupStarts, rows: usize) -> ListGroups {
        ListGroups(Wrapped::new(starts, rows))
    }
}

/// Groups whose rows wrap into lines of a fixed length (the lines of a grid, the columns of the list view), each
/// group starting a new line. Not grouped, all rows are one block without a head.
#[derive(Clone, Debug, Default)]
pub(super) struct Wrapped {
    starts: GroupStarts,
    /// The lines before each group.
    before: Arc<[u32]>,
}

/// Where a row is among wrapped groups.
pub(super) struct Place {
    /// The group heads up to and including the one of the row's group (none when not grouped).
    pub(super) heads: usize,
    /// The lines before the row's line.
    pub(super) line: usize,
    /// The row's position in its line.
    pub(super) slot: usize,
}

/// One group of wrapped rows, or all rows when they are not grouped.
pub(super) struct Block {
    /// Its position among the blocks.
    index: usize,
    /// The group heads up to and including its own (none when not grouped).
    pub(super) heads: usize,
    /// The lines before its first.
    pub(super) before: usize,
    pub(super) rows: Rows,
}

impl Block {
    /// The rows of line `line` of the block, in lines of `per` rows (none past its last line).
    pub(super) fn line(&self, line: usize, per: usize) -> Rows {
        let end = self.rows.end().as_usize();
        let start = self.rows.start().as_usize().saturating_add(line.saturating_mul(per)).min(end);
        Rows::new(Row::new(start), Row::new(start.saturating_add(per).min(end)))
    }

    /// How many lines of `per` rows the block has.
    pub(super) fn lines(&self, per: usize) -> usize {
        self.rows.len().div_ceil(per)
    }
}

/// A direction along the lines.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Toward {
    Back,
    Forward,
}

impl Wrapped {
    fn new(starts: GroupStarts, per: usize) -> Wrapped {
        let mut lines = 0u32;
        let before = (0..starts.len())
            .map(|g| {
                let mine = lines;
                if let Some(next) = starts.0.get(g + 1) {
                    lines += next.since(starts.0[g]).div_ceil(per.max(1)) as u32;
                }
                mine
            })
            .collect();
        Wrapped { starts, before }
    }

    pub(super) fn starts(&self) -> &GroupStarts {
        &self.starts
    }

    /// The place of `row` in lines of `per` rows.
    pub(super) fn place(&self, row: Row, per: usize) -> Place {
        let (heads, before, start) = match self.starts.group_of(row) {
            Some(g) => (g.as_usize() + 1, self.before[g.as_usize()] as usize, self.starts.start(g)),
            None => (0, 0, Row::FIRST),
        };
        let inside = row.since(start);
        Place { heads, line: before + inside / per, slot: inside % per }
    }

    /// How many blocks there are.
    fn blocks(&self) -> usize {
        self.starts.len().max(1)
    }

    /// The block at `index` in an order of `n` rows.
    fn block_at(&self, index: usize, n: usize) -> Block {
        if self.starts.is_empty() {
            return Block { index: 0, heads: 0, before: 0, rows: Rows::all(n) };
        }
        let rows = self.starts.rows(GroupIx::new(index), n);
        Block { index, heads: index + 1, before: self.before[index] as usize, rows }
    }

    /// The block of group `g` in an order of `n` rows.
    pub(super) fn block(&self, g: GroupIx, n: usize) -> Block {
        self.block_at(g.as_usize(), n)
    }

    /// The block that contains `row`.
    fn block_of(&self, row: Row, n: usize) -> Block {
        self.block_at(self.starts.group_of(row).map_or(0, GroupIx::as_usize), n)
    }

    /// All lines of an order of `n` rows, in lines of `per` rows.
    pub(super) fn lines(&self, per: usize, n: usize) -> usize {
        let last = self.block_at(self.blocks() - 1, n);
        last.before + last.lines(per)
    }

    /// The line at distance `pos` along the lines, each `unit` long, with `head` of room before each group's first
    /// line: its block and the line's position in it (the first for the room of the head, past the block's last
    /// line behind the last block).
    pub(super) fn line_at(&self, pos: f32, head: f32, unit: f32, n: usize) -> (Block, usize) {
        let top = |g: usize| g as f32 * head + self.before[g] as f32 * unit;
        // The last group whose head starts at or before `pos` (binary search, no allocation).
        let (mut lo, mut hi) = (0, self.starts.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if top(mid) <= pos { lo = mid + 1 } else { hi = mid }
        }
        let block = self.block_at(lo.saturating_sub(1), n);
        let begin = block.heads as f32 * head + block.before as f32 * unit;
        (block, ((pos - begin) / unit).floor().max(0.0) as usize)
    }

    /// The row one line from `row` in the same position of its line, in lines of `per` rows: within its group, else
    /// in the nearest line of the group before or after it; the last row of a shorter line. `None` when there is no
    /// line that way.
    pub(super) fn across(&self, row: Row, per: usize, toward: Toward, n: usize) -> Option<Row> {
        let block = self.block_of(row, n);
        let (inside, len) = (row.since(block.rows.start()), block.rows.len());
        let slot = inside % per;
        match toward {
            Toward::Back if inside >= per => Some(row.back(per)),
            Toward::Back => {
                let before = self.block_at(block.index.checked_sub(1)?, n);
                let last = before.rows.len().checked_sub(1)?;
                Some(before.rows.start().forward((last / per * per + slot).min(last)))
            }
            Toward::Forward if inside + per < len => Some(row.forward(per)),
            Toward::Forward if inside / per < len.saturating_sub(1) / per => Some(block.rows.end().back(1)),
            Toward::Forward => {
                if block.index + 1 >= self.blocks() {
                    return None;
                }
                let after = self.block_at(block.index + 1, n);
                let last = after.rows.len().checked_sub(1)?;
                Some(after.rows.start().forward(slot.min(last)))
            }
        }
    }
}
