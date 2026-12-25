//! Geometry of the views in content coordinates (origin = top left of the scrollable content): where a [`Row`]
//! is, which rows are visible, which row is under the pointer, and where the arrow keys lead. Everything is
//! computed from the row – no per-item layout state – so 100,000 items cost nothing until they are seen; only the
//! lines of pictures in their own shapes ([`PictureLines`]) are built ahead, as each depends on those before it.
//! Grouped ("Group by"), every layout leaves room for a head before each group ([`Layout::group_head`]): above the
//! group's first row in the details, above a new line of cells in a grid, above the group's block of columns in the
//! list view. Only the groups' first rows are kept (and the lines before each group where rows wrap), and a row's
//! position adds the heads above it (a binary search). The head of the group the visible area begins in stays at
//! the area's leading edge while its group scrolls past ([`Layout::pinned_head`]): at the top in the views that
//! scroll down, until the next group's head pushes it out; at the left in the list view, which scrolls sideways.

mod groups;
mod lines;

pub use groups::{GridGroups, GroupIx, GroupStarts, ListGroups};
pub use lines::{Aspect, PictureLines};

use filemar_fs::listing::{Row, Rows};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::theme::metrics as m;
use groups::Toward;

/// Height of a group's head.
pub const GROUP_HEAD: f32 = 34.0;

/// Where a group's head is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadPin {
    /// At its place before the group's first row.
    InPlace,
    /// Held at the leading edge of the visible area while its group scrolls past, over the rows there.
    Pinned,
}

/// A group's head where it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedHead {
    pub group: GroupIx,
    pub rect: Rect,
    pub pin: HeadPin,
}

impl PlacedHead {
    /// The head moved by `d` (content to window coordinates).
    pub fn translate(self, d: V2) -> PlacedHead {
        PlacedHead { rect: self.rect.translate(d), ..self }
    }
}

#[derive(Clone, Debug)]
pub enum Layout {
    /// One row per item below the column header, a head above each group's first row.
    Details { row_h: f32, top: f32, width: f32, groups: GroupStarts },
    /// Columns filled top to bottom, scrolling sideways (Explorer's list view); each group is a block of columns
    /// below its head.
    List { row_h: f32, col_w: f32, rows: usize, groups: ListGroups },
    /// Cells filled left to right, scrolling down (tiles, icons); each group starts a new line below its head.
    /// `margin` is the room around all cells, `gap` the room between two cells; both are zero where the cells
    /// touch each other and the edges (the media views' tiles).
    Grid { cell: V2, cols: usize, groups: GridGroups, margin: f32, gap: f32 },
    /// Pictures in their own shapes, filled left to right into lines as wide as the list, scrolling down; each group
    /// starts a new line below its head.
    Lines(PictureLines),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
}

const M: f32 = m::LIST_MARGIN;
const GAP: f32 = m::GRID_GAP;

impl Layout {
    /// Details rows for icons of `icon` points (zoom).
    pub fn details(width: f32, icon: f32, groups: GroupStarts) -> Layout {
        let row_h = (icon + m::ZOOM_ROW_PAD).max(m::LIST_ROW_HEIGHT);
        Layout::Details { row_h, top: m::LIST_HEADER_HEIGHT, width, groups }
    }

    /// The groups of the shown order the layout was made for.
    pub fn groups(&self) -> &GroupStarts {
        match self {
            Layout::Details { groups, .. } => groups,
            Layout::List { groups, .. } => groups.0.starts(),
            Layout::Grid { groups, .. } => groups.0.starts(),
            Layout::Lines(lines) => lines.groups(),
        }
    }

    /// The head of group `g` in an order of `n` rows: above the group's first row or line, as wide as the rows
    /// (details), the line of cells (grid) or the group's columns (list).
    pub fn group_head(&self, g: GroupIx, n: usize) -> Rect {
        let at = g.as_usize() as f32;
        match *self {
            Layout::Details { row_h, top, width, ref groups } => {
                let y = top + groups.start(g).as_usize() as f32 * row_h + at * GROUP_HEAD;
                Rect::from_min_size(v2(M, y), v2(width, GROUP_HEAD))
            }
            Layout::List { col_w, rows, ref groups, .. } => {
                let block = groups.0.block(g, n);
                let width = block.lines(rows).max(1) as f32 * col_w - GAP;
                Rect::from_min_size(v2(M + block.before as f32 * col_w, M), v2(width, GROUP_HEAD))
            }
            Layout::Grid { cell, cols, ref groups, margin, gap } => {
                let block = groups.0.block(g, n);
                let y = margin + at * GROUP_HEAD + block.before as f32 * (cell.y + gap);
                Rect::from_min_size(v2(margin, y), v2(cols as f32 * (cell.x + gap) - gap, GROUP_HEAD))
            }
            Layout::Lines(ref lines) => lines.head(g),
        }
    }

    /// The head of the group the visible area `seen` (content coordinates, without a sticky column header) begins
    /// in, held at the area's leading edge while the group scrolls past, in an order of `n` rows: below the top edge
    /// where the rows scroll down, pushed up by the next group's head; from the left edge to the end of the group's
    /// columns in the list view. `None`: not grouped, or the head is at its place in view.
    pub fn pinned_head(&self, seen: Rect, n: usize) -> Option<PlacedHead> {
        let g = match *self {
            Layout::Details { row_h, top, ref groups, .. } => Self::details_group(seen.top(), row_h, top, groups)?.0,
            Layout::Grid { cell, ref groups, margin, gap, .. } => {
                groups.0.line_at(seen.top() - margin, GROUP_HEAD, cell.y + gap, n).0.group()?
            }
            Layout::Lines(ref lines) => lines.group_at(seen.top())?,
            Layout::List { col_w, ref groups, .. } => {
                let g = groups.0.line_at(seen.left() - M, 0.0, col_w, n).0.group()?;
                let head = self.group_head(g, n);
                let rect = Rect::from_min_max(v2(seen.left(), head.top()), head.max);
                return (head.left() < seen.left() && rect.is_positive()).then_some(PlacedHead {
                    group: g,
                    rect,
                    pin: HeadPin::Pinned,
                });
            }
        };
        let head = self.group_head(g, n);
        if head.top() >= seen.top() {
            return None;
        }
        let next = g.as_usize() + 1;
        let pushed = (next < self.groups().len()).then(|| self.group_head(GroupIx::new(next), n).top() - GROUP_HEAD);
        let y = pushed.map_or(seen.top(), |pushed| pushed.min(seen.top()));
        Some(PlacedHead { group: g, rect: head.translate(v2(0.0, y - head.top())), pin: HeadPin::Pinned })
    }

    /// The heads to draw beside `rows` with `seen` visible, in an order of `n` rows: those at their place, then the
    /// pinned one, which takes the place of its group's head and lies over the others.
    pub fn heads_beside(&self, rows: Rows, seen: Rect, n: usize) -> impl Iterator<Item = PlacedHead> + '_ {
        let pinned = self.pinned_head(seen, n);
        let skipped = pinned.map(|head| head.group);
        let range = self.groups().beside(rows).map_or(0..0, |(first, last)| first.as_usize()..last.as_usize() + 1);
        let in_place = range.map(GroupIx::new).filter(move |&g| Some(g) != skipped).map(move |group| PlacedHead {
            group,
            rect: self.group_head(group, n),
            pin: HeadPin::InPlace,
        });
        in_place.chain(pinned)
    }

    /// The head at `p` with `seen` visible, in an order of `n` rows: the pinned head over the others.
    pub fn head_at(&self, p: V2, seen: Rect, n: usize) -> Option<PlacedHead> {
        if let Some(pinned) = self.pinned_head(seen, n).filter(|head| head.rect.contains(p)) {
            return Some(pinned);
        }
        let group = self.group_at(p, n)?;
        Some(PlacedHead { group, rect: self.group_head(group, n), pin: HeadPin::InPlace })
    }

    /// Whether `p` lies on the pinned head with `seen` visible: the rows under it are covered.
    pub fn on_pinned_head(&self, p: V2, seen: Rect, n: usize) -> bool {
        self.pinned_head(seen, n).is_some_and(|head| head.rect.contains(p))
    }

    /// The group whose head is at `p`, in an order of `n` rows.
    pub fn group_at(&self, p: V2, n: usize) -> Option<GroupIx> {
        let g = match *self {
            Layout::Details { row_h, top, ref groups, .. } => Self::details_group(p.y, row_h, top, groups)?.0,
            Layout::List { col_w, ref groups, .. } => groups.0.line_at(p.x - M, 0.0, col_w, n).0.group()?,
            Layout::Grid { cell, ref groups, margin, gap, .. } => {
                groups.0.line_at(p.y - margin, GROUP_HEAD, cell.y + gap, n).0.group()?
            }
            Layout::Lines(ref lines) => lines.group_at(p.y)?,
        };
        self.group_head(g, n).contains(p).then_some(g)
    }

    /// The last group of the details whose head starts at or above height `y` (the first for a height above them
    /// all), with the top of its head; `None`: not grouped.
    fn details_group(y: f32, row_h: f32, top: f32, groups: &GroupStarts) -> Option<(GroupIx, f32)> {
        let last = groups.len().checked_sub(1)?;
        let head_top = |g: usize| top + groups.start(GroupIx::new(g)).as_usize() as f32 * row_h + g as f32 * GROUP_HEAD;
        // Binary search, no allocation.
        let (mut lo, mut hi) = (0, last + 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if head_top(mid) <= y { lo = mid + 1 } else { hi = mid }
        }
        let g = lo.saturating_sub(1);
        Some((GroupIx::new(g), head_top(g)))
    }

    /// The details row at height `y` (the first row of a group for its header), not clamped to the item count.
    fn details_row(y: f32, row_h: f32, top: f32, groups: &GroupStarts) -> Row {
        let Some((g, head_top)) = Self::details_group(y, row_h, top, groups) else {
            return Row::new(((y - top) / row_h).floor().max(0.0) as usize);
        };
        let inside = ((y - head_top - GROUP_HEAD) / row_h).floor().max(0.0) as usize;
        groups.start(g).forward(inside)
    }

    /// Headers above (and including the one of) row `row`'s group.
    fn heads_through(groups: &GroupStarts, row: Row) -> usize {
        groups.group_of(row).map_or(0, |g| g.as_usize() + 1)
    }

    /// Room above the rows of the list view for the groups' heads.
    fn list_head(groups: &ListGroups) -> f32 {
        if groups.0.starts().is_empty() { 0.0 } else { GROUP_HEAD }
    }

    /// List columns for icons of `icon` points (zoom), in the groups starting at `starts`.
    pub fn list(viewport: V2, icon: f32, starts: GroupStarts) -> Layout {
        let row_h = (icon + m::ZOOM_ROW_PAD).max(m::LIST_ITEM_HEIGHT);
        let col_w = m::LIST_COLUMN_WIDTH + (icon - m::ICON_SMALL).max(0.0) * 4.0;
        let head = if starts.is_empty() { 0.0 } else { GROUP_HEAD };
        let rows = (((viewport.y - 2.0 * M - head) / row_h).floor() as usize).max(1);
        Layout::List { row_h, col_w, rows, groups: ListGroups::new(starts, rows) }
    }

    /// Tiles for icons of `icon` points (zoom), in the groups starting at `starts`.
    pub fn tiles(viewport: V2, icon: f32, starts: GroupStarts) -> Layout {
        let w = m::TILE_WIDTH + (icon - m::TILE_ICON) * 2.0;
        let h = (icon + 2.0 * m::ZOOM_ROW_PAD).max(m::TILE_HEIGHT);
        Layout::grid(v2(w, h), viewport, starts)
    }

    /// Cells of size `cell`, as many in a line as fit, in the groups starting at `starts`.
    pub fn grid(cell: V2, viewport: V2, starts: GroupStarts) -> Layout {
        let cols = (((viewport.x - 2.0 * M + GAP) / (cell.x + GAP)).floor() as usize).max(1);
        Layout::Grid { cell, cols, groups: GridGroups::new(starts, cols), margin: M, gap: GAP }
    }

    /// A grid of `cols` cells in a line, not grouped.
    pub fn plain_grid(cell: V2, cols: usize) -> Layout {
        Layout::Grid { cell, cols, groups: GridGroups::default(), margin: M, gap: GAP }
    }

    /// A grid of `cols` cells in a line that touch each other and the edges, in the groups starting at `starts`.
    pub fn flush_grid(cell: V2, cols: usize, starts: GroupStarts) -> Layout {
        Layout::Grid { cell, cols, groups: GridGroups::new(starts, cols), margin: 0.0, gap: 0.0 }
    }

    pub fn content_size(&self, n: usize, viewport: V2) -> V2 {
        match *self {
            Layout::Details { row_h, top, width, ref groups } => {
                v2(width + 2.0 * M, top + n as f32 * row_h + groups.len() as f32 * GROUP_HEAD + M)
            }
            Layout::List { col_w, rows, ref groups, .. } => {
                v2(groups.0.lines(rows, n) as f32 * col_w + 2.0 * M, viewport.y)
            }
            Layout::Grid { cell, cols, ref groups, margin, gap } => {
                let heads = groups.0.starts().len() as f32 * GROUP_HEAD;
                v2(viewport.x, heads + groups.0.lines(cols, n) as f32 * (cell.y + gap) + 2.0 * margin)
            }
            Layout::Lines(ref lines) => v2(viewport.x, lines.bottom()),
        }
    }

    pub fn item_rect(&self, row: Row) -> Rect {
        let at = row.as_usize();
        match *self {
            Layout::Details { row_h, top, width, ref groups } => {
                let heads = Self::heads_through(groups, row) as f32 * GROUP_HEAD;
                Rect::from_min_size(v2(M, top + at as f32 * row_h + heads), v2(width, row_h))
            }
            Layout::List { row_h, col_w, rows, ref groups } => {
                let place = groups.0.place(row, rows);
                let y = M + Self::list_head(groups) + place.slot as f32 * row_h;
                Rect::from_min_size(v2(M + place.line as f32 * col_w, y), v2(col_w - GAP, row_h))
            }
            Layout::Grid { cell, cols, ref groups, margin, gap } => {
                let place = groups.0.place(row, cols);
                let y = margin + place.heads as f32 * GROUP_HEAD + place.line as f32 * (cell.y + gap);
                Rect::from_min_size(v2(margin + place.slot as f32 * (cell.x + gap), y), cell)
            }
            Layout::Lines(ref lines) => lines.rect(row),
        }
    }

    /// What has to be in view for row `row` to be seen: its rectangle, and where the rows scroll down in groups, the
    /// room above it that the pinned head covers.
    pub fn reveal_rect(&self, row: Row) -> Rect {
        let rect = self.item_rect(row);
        let pins_above = match self {
            Layout::Details { .. } | Layout::Grid { .. } | Layout::Lines(_) => !self.groups().is_empty(),
            Layout::List { .. } => false,
        };
        if pins_above { Rect::from_min_max(v2(rect.left(), rect.top() - GROUP_HEAD), rect.max) } else { rect }
    }

    /// Rows that may overlap `area` (a superset; check [`Self::item_rect`] for exact hits).
    pub fn visible(&self, area: Rect, n: usize) -> Rows {
        let end = Row::new(n);
        // From the line at `a` through the line at `b`, along lines of `per` rows.
        let lines = |groups: &groups::Wrapped, a: f32, b: f32, head: f32, unit: f32, per: usize| {
            let ((first, line_a), (last, line_b)) =
                (groups.line_at(a, head, unit, n), groups.line_at(b, head, unit, n));
            Rows::new(first.line(line_a, per).start(), last.line(line_b, per).end())
        };
        match *self {
            Layout::Details { row_h, top, ref groups, .. } => {
                let first = Self::details_row(area.min.y, row_h, top, groups).min(end);
                let last = Self::details_row(area.max.y, row_h, top, groups).forward(1).min(end);
                Rows::new(first, last)
            }
            Layout::List { col_w, rows, ref groups, .. } => {
                lines(&groups.0, area.min.x - M, area.max.x - M, 0.0, col_w, rows)
            }
            Layout::Grid { cell, cols, ref groups, margin, gap } => {
                lines(&groups.0, area.min.y - margin, area.max.y - margin, GROUP_HEAD, cell.y + gap, cols)
            }
            Layout::Lines(ref lines) => {
                let rows = lines.between(area.min.y, area.max.y);
                Rows::new(rows.start().min(end), rows.end().min(end))
            }
        }
    }

    /// The row under `p`, if any.
    pub fn hit(&self, p: V2, n: usize) -> Option<Row> {
        let row = match *self {
            Layout::Details { row_h, top, width, ref groups } => {
                if p.y < top || p.x < M || p.x > M + width {
                    return None;
                }
                Self::details_row(p.y, row_h, top, groups)
            }
            Layout::List { row_h, col_w, rows, ref groups } => {
                let top = M + Self::list_head(groups);
                if p.x < M || p.y < top {
                    return None;
                }
                let slot = ((p.y - top) / row_h) as usize;
                if slot >= rows {
                    return None;
                }
                let (block, column) = groups.0.line_at(p.x - M, 0.0, col_w, n);
                block.line(column, rows).start().forward(slot)
            }
            Layout::Grid { cell, cols, ref groups, margin, gap } => {
                if p.x < margin || p.y < margin {
                    return None;
                }
                let col = ((p.x - margin) / (cell.x + gap)) as usize;
                if col >= cols {
                    return None;
                }
                let (block, line) = groups.0.line_at(p.y - margin, GROUP_HEAD, cell.y + gap, n);
                block.line(line, cols).start().forward(col)
            }
            Layout::Lines(ref lines) => lines.near(p)?,
        };
        (row < Row::new(n) && self.item_rect(row).contains(p)).then_some(row)
    }

    /// Calls `f` for every row whose rectangle intersects `area` (rubber band).
    pub fn rows_in(&self, area: Rect, n: usize, mut f: impl FnMut(Row)) {
        for row in self.visible(area, n) {
            if self.item_rect(row).intersects(area) {
                f(row);
            }
        }
    }

    /// Distance of one mouse wheel notch with `lines` rows per notch (Settings → Scroll speed): rows of the
    /// details and list views; the icon views move one row of cells per three rows, so the default of 3 moves one
    /// row of cells like Explorer.
    pub fn notch(&self, lines: u32) -> f32 {
        let lines = lines.max(1) as f32;
        match *self {
            Layout::Details { row_h, .. } | Layout::List { row_h, .. } => row_h * lines,
            Layout::Grid { cell, gap, .. } => (cell.y + gap) * lines / 3.0,
            Layout::Lines(ref pictures) => pictures.pitch() * lines / 3.0,
        }
    }

    /// Rows per page for Page Up / Page Down.
    pub fn page(&self, viewport: V2) -> usize {
        match *self {
            Layout::Details { row_h, top, .. } => (((viewport.y - top) / row_h).floor() as usize).max(1),
            Layout::List { rows, .. } => rows,
            Layout::Grid { cell, cols, gap, .. } => ((viewport.y / (cell.y + gap)).floor() as usize).max(1) * cols,
            Layout::Lines(ref lines) => lines.page(viewport.y),
        }
    }

    /// Where a navigation key leads from `row`; `None` if the key does nothing in this view. Across the lines of a
    /// grid and the columns of the list view the keys keep their place in the line over the groups' borders.
    pub fn step(&self, row: Row, nav: Nav, page: usize, n: usize) -> Option<Row> {
        if n == 0 {
            return None;
        }
        let last = Row::new(n - 1);
        let back = |d: usize| row.back(d);
        let forward = |d: usize| row.forward(d).min(last);
        let target = match (self, nav) {
            (_, Nav::Home) => Row::FIRST,
            (_, Nav::End) => last,
            (_, Nav::PageUp) => back(page),
            (_, Nav::PageDown) => forward(page),
            (Layout::Details { .. }, Nav::Left | Nav::Right) => return None,
            (Layout::Details { .. } | Layout::List { .. }, Nav::Up) => back(1),
            (Layout::Details { .. } | Layout::List { .. }, Nav::Down) => forward(1),
            (Layout::List { rows, groups, .. }, Nav::Left) => {
                groups.0.across(row, *rows, Toward::Back, n).unwrap_or(Row::FIRST)
            }
            (Layout::List { rows, groups, .. }, Nav::Right) => {
                groups.0.across(row, *rows, Toward::Forward, n).unwrap_or(last)
            }
            (Layout::Grid { .. } | Layout::Lines(_), Nav::Left) => back(1),
            (Layout::Grid { .. } | Layout::Lines(_), Nav::Right) => forward(1),
            (Layout::Grid { cols, groups, .. }, Nav::Up) => groups.0.across(row, *cols, Toward::Back, n).unwrap_or(row),
            (Layout::Grid { cols, groups, .. }, Nav::Down) => {
                groups.0.across(row, *cols, Toward::Forward, n).unwrap_or(row)
            }
            (Layout::Lines(lines), Nav::Up) => lines.across(row, Toward::Back).unwrap_or(row),
            (Layout::Lines(lines), Nav::Down) => lines.across(row, Toward::Forward).unwrap_or(row).min(last),
        };
        Some(target)
    }
}
