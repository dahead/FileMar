//! Geometry of the views in content coordinates (origin = top left of the scrollable content): where a [`Row`]
//! is, which rows are visible, which row is under the pointer, and where the arrow keys lead. Everything is
//! computed from the row – no per-item layout state – so 100,000 items cost nothing until they are seen.
//! Grouped details ("Group by") put a header above each group's first row: only the groups' first rows are kept,
//! and a row's position adds the headers above it (a binary search).

use filemar_fs::listing::{Row, Rows};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::theme::metrics as m;
use std::sync::Arc;

/// Height of a group header in grouped details.
pub const GROUP_HEAD: f32 = 34.0;

#[derive(Clone, Debug)]
pub enum Layout {
    /// One row per item below the column header; `groups` holds the first row of each group (empty: no groups).
    Details { row_h: f32, top: f32, width: f32, groups: Arc<[Row]> },
    /// Columns filled top to bottom, scrolling sideways (Explorer's list view).
    List { row_h: f32, col_w: f32, rows: usize },
    /// Cells filled left to right, scrolling down (tiles, icons).
    Grid { cell: V2, cols: usize },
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
    pub fn details(width: f32, icon: f32, groups: Arc<[Row]>) -> Layout {
        let row_h = (icon + m::ZOOM_ROW_PAD).max(m::LIST_ROW_HEIGHT);
        Layout::Details { row_h, top: m::LIST_HEADER_HEIGHT, width, groups }
    }

    /// Top of the header of group `g` (grouped details).
    pub fn group_top(&self, g: usize) -> f32 {
        match self {
            Layout::Details { row_h, top, groups, .. } => {
                top + groups[g].as_usize() as f32 * row_h + g as f32 * GROUP_HEAD
            }
            _ => 0.0,
        }
    }

    /// The details row at height `y` (the first row of a group for its header), not clamped to the item count.
    fn details_row(y: f32, row_h: f32, top: f32, groups: &[Row]) -> Row {
        if groups.is_empty() {
            return Row::new(((y - top) / row_h).floor().max(0.0) as usize);
        }
        let head_top = |g: usize| top + groups[g].as_usize() as f32 * row_h + g as f32 * GROUP_HEAD;
        // The last group whose header starts at or above `y` (binary search, no allocation).
        let (mut lo, mut hi) = (0, groups.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if head_top(mid) <= y { lo = mid + 1 } else { hi = mid }
        }
        let g = lo.saturating_sub(1);
        let inside = ((y - head_top(g) - GROUP_HEAD) / row_h).floor().max(0.0) as usize;
        groups[g].forward(inside)
    }

    /// Headers above (and including the one of) row `row`'s group.
    fn heads_through(groups: &[Row], row: Row) -> usize {
        groups.partition_point(|&first| first <= row)
    }

    /// List columns for icons of `icon` points (zoom).
    pub fn list(viewport: V2, icon: f32) -> Layout {
        let row_h = (icon + m::ZOOM_ROW_PAD).max(m::LIST_ITEM_HEIGHT);
        let col_w = m::LIST_COLUMN_WIDTH + (icon - m::ICON_SMALL).max(0.0) * 4.0;
        let rows = (((viewport.y - 2.0 * M) / row_h).floor() as usize).max(1);
        Layout::List { row_h, col_w, rows }
    }

    /// Tiles for icons of `icon` points (zoom).
    pub fn tiles(viewport: V2, icon: f32) -> Layout {
        let w = m::TILE_WIDTH + (icon - m::TILE_ICON) * 2.0;
        let h = (icon + 2.0 * m::ZOOM_ROW_PAD).max(m::TILE_HEIGHT);
        Layout::grid(v2(w, h), viewport)
    }

    pub fn grid(cell: V2, viewport: V2) -> Layout {
        let cols = (((viewport.x - 2.0 * M + GAP) / (cell.x + GAP)).floor() as usize).max(1);
        Layout::Grid { cell, cols }
    }

    pub fn content_size(&self, n: usize, viewport: V2) -> V2 {
        match *self {
            Layout::Details { row_h, top, width, ref groups } => {
                v2(width + 2.0 * M, top + n as f32 * row_h + groups.len() as f32 * GROUP_HEAD + M)
            }
            Layout::List { col_w, rows, .. } => v2(n.div_ceil(rows) as f32 * col_w + 2.0 * M, viewport.y),
            Layout::Grid { cell, cols } => v2(viewport.x, n.div_ceil(cols) as f32 * (cell.y + GAP) + 2.0 * M),
        }
    }

    pub fn item_rect(&self, row: Row) -> Rect {
        let at = row.as_usize();
        match *self {
            Layout::Details { row_h, top, width, ref groups } => {
                let heads = Self::heads_through(groups, row) as f32 * GROUP_HEAD;
                Rect::from_min_size(v2(M, top + at as f32 * row_h + heads), v2(width, row_h))
            }
            Layout::List { row_h, col_w, rows } => {
                let (col, line) = (at / rows, at % rows);
                Rect::from_min_size(v2(M + col as f32 * col_w, M + line as f32 * row_h), v2(col_w - GAP, row_h))
            }
            Layout::Grid { cell, cols } => {
                let (line, col) = (at / cols, at % cols);
                Rect::from_min_size(v2(M + col as f32 * (cell.x + GAP), M + line as f32 * (cell.y + GAP)), cell)
            }
        }
    }

    /// Rows that may overlap `area` (a superset; check [`Self::item_rect`] for exact hits).
    pub fn visible(&self, area: Rect, n: usize) -> Rows {
        let end = Row::new(n);
        let clamp = |a: f32, b: f32, unit: f32, per: usize| {
            let first = ((a / unit).floor().max(0.0) as usize).saturating_mul(per);
            let last = ((b / unit).floor().max(0.0) as usize + 1).saturating_mul(per);
            Rows::new(Row::new(first.min(n)), Row::new(last.min(n)))
        };
        match *self {
            Layout::Details { row_h, top, ref groups, .. } => {
                let first = Self::details_row(area.min.y, row_h, top, groups).min(end);
                let last = Self::details_row(area.max.y, row_h, top, groups).forward(1).min(end);
                Rows::new(first, last)
            }
            Layout::List { col_w, rows, .. } => clamp(area.min.x - M, area.max.x - M, col_w, rows),
            Layout::Grid { cell, cols } => clamp(area.min.y - M, area.max.y - M, cell.y + GAP, cols),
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
            Layout::List { row_h, col_w, rows } => {
                if p.x < M || p.y < M {
                    return None;
                }
                let line = ((p.y - M) / row_h) as usize;
                if line >= rows {
                    return None;
                }
                Row::new(((p.x - M) / col_w) as usize * rows + line)
            }
            Layout::Grid { cell, cols } => {
                if p.x < M || p.y < M {
                    return None;
                }
                let col = ((p.x - M) / (cell.x + GAP)) as usize;
                if col >= cols {
                    return None;
                }
                Row::new(((p.y - M) / (cell.y + GAP)) as usize * cols + col)
            }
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
            Layout::Grid { cell, .. } => (cell.y + GAP) * lines / 3.0,
        }
    }

    /// Rows per page for Page Up / Page Down.
    pub fn page(&self, viewport: V2) -> usize {
        match *self {
            Layout::Details { row_h, top, .. } => (((viewport.y - top) / row_h).floor() as usize).max(1),
            Layout::List { rows, .. } => rows,
            Layout::Grid { cell, cols } => ((viewport.y / (cell.y + GAP)).floor() as usize).max(1) * cols,
        }
    }

    /// Where a navigation key leads from `row`; `None` if the key does nothing in this view.
    pub fn step(&self, row: Row, nav: Nav, page: usize, n: usize) -> Option<Row> {
        if n == 0 {
            return None;
        }
        let (at, last_at) = (row.as_usize(), n - 1);
        let last = Row::new(last_at);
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
            (Layout::List { rows, .. }, Nav::Left) => back(*rows),
            (Layout::List { rows, .. }, Nav::Right) => forward(*rows),
            (Layout::Grid { .. }, Nav::Left) => back(1),
            (Layout::Grid { .. }, Nav::Right) => forward(1),
            (Layout::Grid { cols, .. }, Nav::Up) => {
                if at < *cols {
                    row
                } else {
                    row.back(*cols)
                }
            }
            (Layout::Grid { cols, .. }, Nav::Down) => {
                if at + cols <= last_at {
                    row.forward(*cols)
                } else if at / cols < last_at / cols {
                    last
                } else {
                    row
                }
            }
        };
        Some(target)
    }
}
