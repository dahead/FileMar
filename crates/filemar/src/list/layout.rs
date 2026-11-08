//! Geometry of the views in content coordinates (origin = top left of the scrollable content): where row `r`
//! is, which rows are visible, which row is under the pointer, and where the arrow keys lead. Everything is
//! computed from the row number – no per-item layout state – so 100,000 items cost nothing until they are seen.

use super::geom::{Rect, V2, v2};
use crate::theme::metrics as m;
use std::ops::Range;

#[derive(Clone, Copy, Debug)]
pub enum Layout {
    /// One row per item below the column header.
    Details { row_h: f32, top: f32, width: f32 },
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
    pub fn details(width: f32, icon: f32) -> Layout {
        let row_h = (icon + m::ZOOM_ROW_PAD).max(m::LIST_ROW_HEIGHT);
        Layout::Details { row_h, top: m::LIST_HEADER_HEIGHT, width }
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
            Layout::Details { row_h, top, width } => v2(width + 2.0 * M, top + n as f32 * row_h + M),
            Layout::List { col_w, rows, .. } => v2(n.div_ceil(rows) as f32 * col_w + 2.0 * M, viewport.y),
            Layout::Grid { cell, cols } => v2(viewport.x, n.div_ceil(cols) as f32 * (cell.y + GAP) + 2.0 * M),
        }
    }

    pub fn item_rect(&self, row: usize) -> Rect {
        match *self {
            Layout::Details { row_h, top, width } => {
                Rect::from_min_size(v2(M, top + row as f32 * row_h), v2(width, row_h))
            }
            Layout::List { row_h, col_w, rows } => {
                let (col, line) = (row / rows, row % rows);
                Rect::from_min_size(v2(M + col as f32 * col_w, M + line as f32 * row_h), v2(col_w - GAP, row_h))
            }
            Layout::Grid { cell, cols } => {
                let (line, col) = (row / cols, row % cols);
                Rect::from_min_size(v2(M + col as f32 * (cell.x + GAP), M + line as f32 * (cell.y + GAP)), cell)
            }
        }
    }

    /// Rows that may overlap `area` (a superset; check [`Self::item_rect`] for exact hits).
    pub fn visible(&self, area: Rect, n: usize) -> Range<usize> {
        let clamp = |a: f32, b: f32, unit: f32, per: usize| {
            let first = ((a / unit).floor().max(0.0) as usize).saturating_mul(per);
            let last = ((b / unit).floor().max(0.0) as usize + 1).saturating_mul(per);
            first.min(n)..last.min(n)
        };
        match *self {
            Layout::Details { row_h, top, .. } => clamp(area.min.y - top, area.max.y - top, row_h, 1),
            Layout::List { col_w, rows, .. } => clamp(area.min.x - M, area.max.x - M, col_w, rows),
            Layout::Grid { cell, cols } => clamp(area.min.y - M, area.max.y - M, cell.y + GAP, cols),
        }
    }

    /// The row under `p`, if any.
    pub fn hit(&self, p: V2, n: usize) -> Option<usize> {
        let row = match *self {
            Layout::Details { row_h, top, width } => {
                if p.y < top || p.x < M || p.x > M + width {
                    return None;
                }
                ((p.y - top) / row_h) as usize
            }
            Layout::List { row_h, col_w, rows } => {
                if p.x < M || p.y < M {
                    return None;
                }
                let line = ((p.y - M) / row_h) as usize;
                if line >= rows {
                    return None;
                }
                ((p.x - M) / col_w) as usize * rows + line
            }
            Layout::Grid { cell, cols } => {
                if p.x < M || p.y < M {
                    return None;
                }
                let col = ((p.x - M) / (cell.x + GAP)) as usize;
                if col >= cols {
                    return None;
                }
                ((p.y - M) / (cell.y + GAP)) as usize * cols + col
            }
        };
        (row < n && self.item_rect(row).contains(p)).then_some(row)
    }

    /// Calls `f` for every row whose rectangle intersects `area` (rubber band).
    pub fn rows_in(&self, area: Rect, n: usize, mut f: impl FnMut(usize)) {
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
    pub fn step(&self, row: usize, nav: Nav, page: usize, n: usize) -> Option<usize> {
        if n == 0 {
            return None;
        }
        let last = n - 1;
        let back = |d: usize| row.saturating_sub(d);
        let forward = |d: usize| (row + d).min(last);
        let target = match (self, nav) {
            (_, Nav::Home) => 0,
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
                if row < *cols {
                    row
                } else {
                    row - cols
                }
            }
            (Layout::Grid { cols, .. }, Nav::Down) => {
                if row + cols <= last {
                    row + cols
                } else if row / cols < last / cols {
                    last
                } else {
                    row
                }
            }
        };
        Some(target)
    }
}
