//! The column header of the rows: the shown columns with their offsets and widths (laid out by the `widths` module
//! from the folder's look), the sticky header bar with its labels, sort chevron and the column being moved, and what
//! the pointer is doing with it.

use super::auto;
use crate::columns::ColumnSpec;
use crate::core::ListCore;
use filemar_core::settings::ColumnId;
use filemar_fs::listing::SortDirection;
use filemar_i18n::t;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::look::ArrowForm;
use filemar_ui_base::theme::look::{Part, SortMark, State, Surface};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::Rgba;

/// A shown column: its description, its offset from the left content edge and its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownColumn {
    pub column: ColumnId,
    pub spec: &'static ColumnSpec,
    pub x: f32,
    pub width: f32,
}

impl ShownColumn {
    /// The offset of the column's right border.
    pub fn right(&self) -> f32 {
        self.x + self.width
    }
}

/// The width of a column: one the user gave it, its auto width, or the one shown while a border is dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnWidth {
    pub column: ColumnId,
    pub width: f32,
}

impl ColumnWidth {
    /// The width of `column` among `widths`.
    pub(super) fn of(widths: &[ColumnWidth], column: ColumnId) -> Option<f32> {
        widths.iter().find(|w| w.column == column).map(|w| w.width)
    }
}

/// What the pointer is doing with the header.
#[derive(Default)]
pub(super) enum HeaderGesture {
    #[default]
    Idle,
    /// The column is pressed, until released (a click) or dragged: the pointer's x at the press and its offset inside
    /// the column.
    Pressed { column: ColumnId, x: f32, grab: f32 },
    /// The column is dragged to a new position, held at the pointer's offset inside it.
    Moving { column: ColumnId, grab: f32 },
    /// The right border of the column is dragged: the pointer's x at the press, the shown widths then, and the
    /// widths shown now (none before the pointer moved); they reach the settings on release.
    Resizing { column: ColumnId, x: f32, start: Vec<ColumnWidth>, live: Vec<ColumnWidth> },
}

#[derive(Default)]
pub struct Header {
    /// The shown columns, from the left.
    pub cols: Vec<ShownColumn>,
    pub(super) gesture: HeaderGesture,
    /// The header bar in window coordinates and the x of the content's left edge (last paint).
    pub bar: Rect,
    pub left: f32,
    /// Width the columns fit into (last paint).
    pub avail: f32,
    /// The columns' auto widths (measured from their contents).
    pub auto: auto::AutoWidths,
}

impl Header {
    pub fn total_width(&self) -> f32 {
        self.cols.last().map_or(0.0, ShownColumn::right)
    }

    /// The shown column `column`, if it is shown.
    pub fn column(&self, column: ColumnId) -> Option<ShownColumn> {
        self.cols.iter().copied().find(|c| c.column == column)
    }

    /// The pointer is busy with the header (resize or move): the body ignores it.
    pub fn is_busy(&self) -> bool {
        match self.gesture {
            HeaderGesture::Idle => false,
            HeaderGesture::Pressed { .. } | HeaderGesture::Moving { .. } | HeaderGesture::Resizing { .. } => true,
        }
    }

    /// The column whose right border is at `p`. The last border is the list's right edge while the columns fill
    /// the list: no grip there.
    pub fn grip_at(&self, p: V2) -> Option<ColumnId> {
        let fills = self.total_width() <= self.avail + 0.5;
        let n = self.cols.len().saturating_sub(usize::from(fills));
        self.cols[..n].iter().rev().find_map(|c| {
            let edge = self.left + c.right();
            ((p.x - edge).abs() <= m::COLUMN_GRIP).then_some(c.column)
        })
    }

    pub fn column_at(&self, p: V2) -> Option<ShownColumn> {
        self.cols.iter().copied().find(|c| p.x >= self.left + c.x && p.x < self.left + c.right())
    }

    /// Whether the pointer at `p` is on a border grip (resize cursor).
    pub fn on_grip(&self, p: V2) -> bool {
        self.resizing().is_some() || (self.bar.contains(p) && self.grip_at(p).is_some())
    }

    /// The column whose border is being dragged.
    pub(super) fn resizing(&self) -> Option<ColumnId> {
        match self.gesture {
            HeaderGesture::Resizing { column, .. } => Some(column),
            HeaderGesture::Idle | HeaderGesture::Pressed { .. } | HeaderGesture::Moving { .. } => None,
        }
    }

    /// The width of `column` while a border is dragged.
    pub(super) fn live_width(&self, column: ColumnId) -> Option<f32> {
        match &self.gesture {
            HeaderGesture::Resizing { live, .. } => ColumnWidth::of(live, column),
            HeaderGesture::Idle | HeaderGesture::Pressed { .. } | HeaderGesture::Moving { .. } => None,
        }
    }

    /// The column the pointer holds down or moves (drawn pressed).
    fn held(&self) -> Option<ColumnId> {
        match self.gesture {
            HeaderGesture::Pressed { column, .. } | HeaderGesture::Moving { column, .. } => Some(column),
            HeaderGesture::Idle | HeaderGesture::Resizing { .. } => None,
        }
    }

    /// The shown column before which a column dropped at window x `x` lands (the count of columns: at the end).
    pub(super) fn slot_at(&self, x: f32) -> usize {
        self.cols.iter().take_while(|c| self.left + c.x + c.width / 2.0 < x).count()
    }
}

/// Draws the sticky header above the body: `bar` in window coordinates, `left` = x of the content's left edge.
pub(super) fn paint(h: &mut Header, core: &ListCore, painter: &mut Painter, bar: Rect, left: f32, pointer: V2) {
    let p: &Palette = core.palette();
    h.bar = bar;
    h.left = left;
    let rest = p.surface(Part::ColumnHead, State::Rest);
    painter.surface(bar, &Surface { corners: p.look.sizes().list_head, ..rest.clone() }, 0.0);
    let (sort, direction) = (core.shown().sort().key, core.shown().sort().direction);
    let hovering = match h.gesture {
        HeaderGesture::Idle | HeaderGesture::Pressed { .. } => bar.contains(pointer),
        HeaderGesture::Moving { .. } | HeaderGesture::Resizing { .. } => false,
    };
    let hover = if hovering { h.column_at(pointer).map(|c| c.column) } else { None };
    let held = h.held();
    let last = h.cols.last().filter(|_| h.total_width() <= h.avail + 0.5).map(|c| c.column);
    let list_right = bar.right() - p.look.sizes().scroll.reserved();
    painter.clipped(bar, |pt| {
        for &ShownColumn { column: c, spec, x, width: w } in &h.cols {
            let rect = Rect::from_min_size(v2(left + x, bar.top()), v2(w, m::LIST_HEADER_HEIGHT));
            let sorted = c == sort;
            let state = match (held == Some(c), hover == Some(c), sorted) {
                (true, ..) => State::Pressed,
                (false, true, true) => State::ChosenHovered,
                (false, true, false) => State::Hovered,
                (false, false, true) => State::Chosen,
                (false, false, false) => State::Rest,
            };
            let skin = p.surface(Part::ColumnHead, state);
            let sizes = p.look.sizes();
            if state != State::Rest || sizes.head_boxes {
                let mut head = rect.shrink2(sizes.head_inset);
                if sizes.head_boxes && x == 0.0 {
                    // The first box begins with the list, not with its column.
                    head.min.x = bar.left();
                }
                if sizes.head_boxes && last == Some(c) {
                    // The last one ends where the scroll bar begins.
                    head.max.x = list_right + 1.0;
                }
                pt.surface(head, &skin, 0.0);
            }
            // The label stands over its values. The sort chevron never leaves the cell: a label too long for both ends
            // before it.
            let label = pt.shape(t(spec.label), Size::Body, skin.ink_or(p.text_secondary));
            let label_width = f32::from(label.width());
            let (start, end) = (rect.left() + m::CELL_PAD, rect.right() - m::CELL_PAD);
            let middle = rect.center().y;
            let chevron = 2.0 * m::SORT_ARROW_HALF + m::SORT_ARROW_GAP;
            let (label_end, chevron_at) = match (sorted, p.look.sort_mark()) {
                (false, _) => (end, None),
                (true, SortMark::Above) => (end, Some(v2(rect.center().x, rect.top() + m::SORT_ARROW_HALF))),
                (true, SortMark::AtLabel) if spec.align == Align::Left => {
                    let label_end = (start + label_width).min(end - chevron);
                    (label_end, Some(v2(label_end + m::SORT_ARROW_GAP + m::SORT_ARROW_HALF, middle)))
                }
                (true, SortMark::AtLabel | SortMark::AtEdge) => {
                    (end - chevron, Some(v2(end - m::SORT_ARROW_HALF, middle)))
                }
            };
            let label_start = match spec.align {
                Align::Left => start,
                Align::Center => (start + label_end - label_width) / 2.0,
                Align::Right => label_end - label_width,
            };
            let text_clip = Rect::from_min_max(v2(start, rect.top()), v2((label_end + 1.0).max(start), rect.bottom()));
            pt.clipped(text_clip.intersect(bar), |pt| {
                pt.line(&label, label_start.max(start), rect.center().y, Size::Body)
            });
            if let Some(at) = chevron_at {
                sort_arrow(pt, at, direction, p.look.sizes().arrows, skin.mark_or(p.text_secondary));
            }
            // The last head ends with the list: nothing follows that a line would set it apart from.
            let right = match last == Some(c) {
                true if sizes.head_boxes => list_right + 1.0,
                true => continue,
                false => rect.right(),
            };
            let inset = sizes.head_line_inset;
            let line = Rect::from_min_max(v2(right - 1.0, rect.top() + inset), v2(right, rect.bottom() - inset));
            pt.rect(line, 0.0, skin.border);
        }
        pt.rect(Rect::from_min_max(v2(bar.left(), bar.bottom() - 1.0), bar.max), 0.0, rest.border);
        if let HeaderGesture::Moving { column: c, grab } = h.gesture {
            let marker = h.cols.get(h.slot_at(pointer.x)).map_or(left + h.total_width(), |c| left + c.x);
            pt.rect(Rect::from_min_max(v2(marker - 1.0, bar.top()), v2(marker + 1.0, bar.bottom())), 0.0, p.accent);
            let Some(moved) = h.column(c) else { return };
            let w = moved.width;
            let ghost = Rect::from_min_size(v2(pointer.x - grab, bar.top() + 2.0), v2(w, m::LIST_HEADER_HEIGHT - 4.0));
            pt.rect(ghost, p.control_radius(), filemar_ui_base::text::faded(p.popup, 0.92));
            pt.stroke(ghost, p.control_radius(), 1.0, p.divider);
            pt.text(
                v2(ghost.left() + m::CELL_PAD, ghost.center().y),
                Align::Left,
                t(moved.spec.label),
                Size::Body,
                p.text,
            );
        }
    });
}

/// A solid triangle around `center` that points `along` one of the axes: rows of whole pixels, each two shorter than
/// the one before.
pub(super) fn solid_arrow(painter: &mut Painter, center: V2, along: V2, color: Rgba) {
    const ROWS: u8 = 4;
    let center = v2(center.x.floor() + 0.5, center.y.floor() + 0.5);
    for row in 0..ROWS {
        let (row, rows) = (f32::from(row), f32::from(ROWS));
        let half = rows - row - 0.5;
        let middle = center + along * (row - (rows / 2.0 - 1.0));
        let across = v2(along.y.abs(), along.x.abs());
        let reach = across * half + v2(along.x.abs(), along.y.abs()) * 0.5;
        painter.rect(Rect::from_min_max(middle - reach, middle + reach), 0.0, color);
    }
}

/// Sort indicator: a small chevron centered on `center`, pointing down for descending.
fn sort_arrow(painter: &mut Painter, center: V2, direction: SortDirection, form: ArrowForm, color: Rgba) {
    if form == ArrowForm::Solid {
        let along = match direction {
            SortDirection::Ascending => v2(0.0, -1.0),
            SortDirection::Descending => v2(0.0, 1.0),
        };
        return solid_arrow(painter, center, along, color);
    }
    let half = m::SORT_ARROW_HALF;
    let dy = match direction {
        SortDirection::Ascending => -half / 2.0,
        SortDirection::Descending => half / 2.0,
    };
    let points = [center + v2(-half, -dy), center + v2(0.0, dy), center + v2(half, -dy)];
    painter.polyline(&points, 1.2, color);
}
