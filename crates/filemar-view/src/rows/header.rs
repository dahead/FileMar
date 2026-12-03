//! The column header of the rows: the shown columns with their offsets and widths (laid out by the `widths` module
//! from the folder's look), the sticky header bar with its labels, sort chevron and the column being moved, and what
//! the pointer is doing with it.

use super::auto;
use crate::core::ListCore;
use filemar_core::settings::Column;
use filemar_fs::listing::{SortDirection, SortKey};
use filemar_i18n::t;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::{Palette, metrics as m, mix};

#[derive(Default)]
pub struct Header {
    /// Shown columns: (column, x offset from the left content edge, width).
    pub cols: Vec<(Column, f32, f32)>,
    /// Column pressed (x where it was pressed, pointer offset inside it), until released or dragged.
    pub press: Option<(Column, f32, f32)>,
    /// Column being dragged to a new position, with the pointer offset inside it.
    pub drag: Option<(Column, f32)>,
    /// Column whose right border is dragged, with the pointer x at the press.
    pub resize: Option<(Column, f32)>,
    /// The shown widths when the border was pressed.
    pub start: Vec<(Column, f32)>,
    /// The shown widths while a border is dragged (empty otherwise); they reach the settings on release.
    pub live: Vec<(Column, f32)>,
    /// The header bar in window coordinates and the x of the content's left edge (last paint).
    pub bar: Rect,
    pub left: f32,
    /// The trash is shown: "Folder" is the original location, "Date modified" the date of deletion.
    pub trash: bool,
    /// Width the columns fit into (last paint).
    pub avail: f32,
    /// The columns' auto widths (measured from their contents).
    pub auto: auto::AutoWidths,
}

impl Header {
    pub fn total_width(&self) -> f32 {
        self.cols.last().map_or(0.0, |&(_, x, w)| x + w)
    }

    /// The pointer is busy with the header (resize or move): the body ignores it.
    pub fn is_busy(&self) -> bool {
        self.press.is_some() || self.drag.is_some() || self.resize.is_some()
    }

    /// The column whose right border is at `p`. The last border is the list's right edge while the columns fill
    /// the list: no grip there.
    pub fn grip_at(&self, p: V2) -> Option<Column> {
        let fills = self.total_width() <= self.avail + 0.5;
        let n = self.cols.len().saturating_sub(usize::from(fills));
        self.cols[..n].iter().rev().find_map(|&(c, x, w)| {
            let edge = self.left + x + w;
            ((p.x - edge).abs() <= m::COLUMN_GRIP).then_some(c)
        })
    }

    pub fn column_at(&self, p: V2) -> Option<(Column, f32)> {
        self.cols.iter().find_map(|&(c, x, w)| (p.x >= self.left + x && p.x < self.left + x + w).then_some((c, x)))
    }

    /// Whether the pointer at `p` is on a border grip (resize cursor).
    pub fn on_grip(&self, p: V2) -> bool {
        self.resize.is_some() || (self.bar.contains(p) && self.grip_at(p).is_some())
    }
}

pub fn label(c: Column) -> &'static str {
    match c {
        Column::Name => t("common.name"),
        Column::Modified => t("common.date_modified"),
        Column::Type => t("common.type"),
        Column::Size => t("common.size"),
        Column::Created => t("common.date_created"),
        Column::Accessed => t("common.date_accessed"),
        Column::Changed => t("common.date_changed"),
        Column::Attributes => t("common.attributes"),
        Column::Status => t("list.status"),
        Column::Folder => t("list.folder"),
        Column::Match => t("list.match"),
        Column::Dimensions => t("list.dimensions"),
        Column::Duration => t("list.duration"),
        Column::Compare => t("list.compare_column"),
        Column::Tags => t("common.tags"),
        Column::Hash => t("compare.hash_column"),
        Column::Checksum => t("compare.checksum_column"),
    }
}

/// The header of column `c`; in the trash the folder and date columns say what they hold there.
pub(super) fn header_label(c: Column, trash: bool) -> &'static str {
    match c {
        Column::Folder if trash => t("list.original_location"),
        Column::Modified if trash => t("list.date_deleted"),
        _ => label(c),
    }
}

pub(super) fn sort_key(c: Column) -> Option<SortKey> {
    match c {
        Column::Name => Some(SortKey::Name),
        Column::Modified => Some(SortKey::Modified),
        Column::Type => Some(SortKey::Type),
        Column::Size => Some(SortKey::Size),
        Column::Created => Some(SortKey::Created),
        Column::Accessed => Some(SortKey::Accessed),
        Column::Changed => Some(SortKey::Changed),
        Column::Compare => Some(SortKey::Compare),
        Column::Tags => Some(SortKey::Tags),
        Column::Attributes
        | Column::Status
        | Column::Folder
        | Column::Match
        | Column::Dimensions
        | Column::Duration
        | Column::Hash
        | Column::Checksum => None,
    }
}

/// Draws the sticky header above the body: `bar` in window coordinates, `left` = x of the content's left edge.
pub(super) fn paint(h: &mut Header, core: &ListCore, painter: &mut Painter, bar: Rect, left: f32, pointer: V2) {
    let p: &Palette = core.palette();
    h.bar = bar;
    h.left = left;
    painter.rect(bar, 0.0, p.content);
    painter.rect(Rect::from_min_max(v2(bar.left(), bar.bottom() - 1.0), bar.max), 0.0, p.divider);
    let (sort, direction) = (core.shown().sort().key, core.shown().sort().direction);
    let hover = (bar.contains(pointer) && h.drag.is_none() && h.resize.is_none()).then(|| h.column_at(pointer));
    painter.clipped(bar, |pt| {
        for &(c, x, w) in &h.cols {
            let rect = Rect::from_min_size(v2(left + x, bar.top()), v2(w, m::LIST_HEADER_HEIGHT));
            let pressed = h.press.is_some_and(|(pc, ..)| pc == c) || h.drag.is_some_and(|(d, _)| d == c);
            let fill = if pressed {
                Some(mix(p.content, p.text, 0.10))
            } else if hover.flatten().is_some_and(|(hc, _)| hc == c) {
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
                    header_label(c, h.trash),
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
        if let Some((c, grab)) = h.drag {
            let slot = h.cols.iter().take_while(|&&(_, x, w)| left + x + w / 2.0 < pointer.x).count();
            let marker = h.cols.get(slot).map_or(left + h.total_width(), |&(_, x, _)| left + x);
            pt.rect(Rect::from_min_max(v2(marker - 1.0, bar.top()), v2(marker + 1.0, bar.bottom())), 0.0, p.accent);
            let w = h.cols.iter().find(|e| e.0 == c).map_or(100.0, |e| e.2);
            let ghost = Rect::from_min_size(v2(pointer.x - grab, bar.top() + 2.0), v2(w, m::LIST_HEADER_HEIGHT - 4.0));
            pt.rect(ghost, m::RADIUS_CONTROL as f32, filemar_ui_base::text::faded(p.popup, 0.92));
            pt.stroke(ghost, m::RADIUS_CONTROL as f32, 1.0, p.divider);
            pt.text(
                v2(ghost.left() + m::CELL_PAD, ghost.center().y),
                Align::Left,
                header_label(c, h.trash),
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
