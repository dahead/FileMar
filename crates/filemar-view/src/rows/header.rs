//! The column header of the rows: the shown columns with their offsets and widths (laid out by the `widths` module
//! from the folder's look), the sticky header bar with its labels, sort chevron and the column being moved, and what
//! the pointer is doing with it.

use super::auto;
use super::list_kind::ListKind;
use crate::columns::ColumnSpec;
use crate::core::ListCore;
use filemar_core::settings::ColumnId;
use filemar_fs::listing::{SortDirection, SortKey};
use filemar_i18n::t;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::{Palette, metrics as m, mix};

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
    /// What the list shows: the trash names two of its columns for what they hold there.
    pub(super) kind: ListKind,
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

/// The header of `spec` in a list of `kind`; in the trash the folder and date columns say what they hold there.
pub(super) fn header_label(spec: &ColumnSpec, kind: ListKind) -> &'static str {
    match kind {
        ListKind::Trash if spec.id == ColumnId::new("Folder") => t("list.original_location"),
        ListKind::Trash if spec.id == ColumnId::MODIFIED => t("list.date_deleted"),
        ListKind::Trash | ListKind::Folder | ListKind::Search { .. } | ListKind::Tagged | ListKind::Compare { .. } => {
            t(spec.label)
        }
    }
}

/// The sort keys of the columns that have one, by column.
const SORT_KEYS: [(ColumnId, SortKey); 9] = [
    (ColumnId::NAME, SortKey::Name),
    (ColumnId::MODIFIED, SortKey::Modified),
    (ColumnId::new("Type"), SortKey::Type),
    (ColumnId::SIZE, SortKey::Size),
    (ColumnId::CREATED, SortKey::Created),
    (ColumnId::ACCESSED, SortKey::Accessed),
    (ColumnId::CHANGED, SortKey::Changed),
    (ColumnId::new("Compare"), SortKey::Compare),
    (ColumnId::new("Tags"), SortKey::Tags),
];

pub(super) fn sort_key(c: ColumnId) -> Option<SortKey> {
    SORT_KEYS.iter().find(|(id, _)| *id == c).map(|(_, key)| *key)
}

/// Draws the sticky header above the body: `bar` in window coordinates, `left` = x of the content's left edge.
pub(super) fn paint(h: &mut Header, core: &ListCore, painter: &mut Painter, bar: Rect, left: f32, pointer: V2) {
    let p: &Palette = core.palette();
    h.bar = bar;
    h.left = left;
    painter.rect(bar, 0.0, p.content);
    painter.rect(Rect::from_min_max(v2(bar.left(), bar.bottom() - 1.0), bar.max), 0.0, p.divider);
    let (sort, direction) = (core.shown().sort().key, core.shown().sort().direction);
    let hovering = match h.gesture {
        HeaderGesture::Idle | HeaderGesture::Pressed { .. } => bar.contains(pointer),
        HeaderGesture::Moving { .. } | HeaderGesture::Resizing { .. } => false,
    };
    let hover = if hovering { h.column_at(pointer).map(|c| c.column) } else { None };
    let held = h.held();
    painter.clipped(bar, |pt| {
        for &ShownColumn { column: c, spec, x, width: w } in &h.cols {
            let rect = Rect::from_min_size(v2(left + x, bar.top()), v2(w, m::LIST_HEADER_HEIGHT));
            let fill = if held == Some(c) {
                Some(mix(p.content, p.text, 0.10))
            } else if hover == Some(c) {
                Some(mix(p.content, p.text, 0.05))
            } else {
                None
            };
            if let Some(fill) = fill {
                pt.rect(rect.shrink2(v2(1.0, 2.0)), m::RADIUS_CONTROL as f32, fill);
            }
            // The sort chevron stays at the cell's right edge while the column is resized; the label ends before it.
            let arrow_x = rect.right() - m::CELL_PAD - m::SORT_ARROW_HALF;
            let sorted = sort_key(c) == Some(sort);
            let mut text_clip = rect.shrink2(v2(2.0, 0.0));
            if sorted {
                let end = arrow_x - m::SORT_ARROW_HALF - m::SORT_ARROW_GAP;
                text_clip = Rect::from_min_max(text_clip.min, v2(end.max(text_clip.left()), text_clip.bottom()));
            }
            let text_clip = text_clip.intersect(bar);
            pt.clipped(text_clip, |pt| {
                pt.text(
                    v2(rect.left() + m::CELL_PAD, rect.center().y),
                    Align::Left,
                    header_label(spec, h.kind),
                    Size::Body,
                    p.text_secondary,
                )
            });
            if sorted {
                sort_arrow(pt, v2(arrow_x, rect.center().y), direction, p);
            }
            let line =
                Rect::from_min_max(v2(rect.right() - 1.0, rect.top() + 7.0), v2(rect.right(), rect.bottom() - 7.0));
            pt.rect(line, 0.0, p.divider);
        }
        if let HeaderGesture::Moving { column: c, grab } = h.gesture {
            let marker = h.cols.get(h.slot_at(pointer.x)).map_or(left + h.total_width(), |c| left + c.x);
            pt.rect(Rect::from_min_max(v2(marker - 1.0, bar.top()), v2(marker + 1.0, bar.bottom())), 0.0, p.accent);
            let Some(moved) = h.column(c) else { return };
            let w = moved.width;
            let ghost = Rect::from_min_size(v2(pointer.x - grab, bar.top() + 2.0), v2(w, m::LIST_HEADER_HEIGHT - 4.0));
            pt.rect(ghost, m::RADIUS_CONTROL as f32, filemar_ui_base::text::faded(p.popup, 0.92));
            pt.stroke(ghost, m::RADIUS_CONTROL as f32, 1.0, p.divider);
            pt.text(
                v2(ghost.left() + m::CELL_PAD, ghost.center().y),
                Align::Left,
                header_label(moved.spec, h.kind),
                Size::Body,
                p.text,
            );
        }
    });
}

/// Sort indicator: a small chevron centered on `center`, pointing down for descending.
fn sort_arrow(painter: &mut Painter, center: V2, direction: SortDirection, p: &Palette) {
    let half = m::SORT_ARROW_HALF;
    let dy = match direction {
        SortDirection::Ascending => -half / 2.0,
        SortDirection::Descending => half / 2.0,
    };
    let points = [center + v2(-half, -dy), center + v2(0.0, dy), center + v2(half, -dy)];
    painter.polyline(&points, 1.2, p.text_tertiary);
}
