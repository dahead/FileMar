//! The rows component: what draws items as rows (details) or a grid of cells (list, tiles, icons) and the pieces
//! around them – the column [`Header`] with its widths and auto widths, what the list is ([`ListKind`], which adds
//! columns of its own), the group heads, the rubber band and the empty message. It knows no view and not the list:
//! it works on a [`RowsCx`] (the list as the views see it, the [`RowFacts`] its cells need, the header it paints,
//! the groups). The classic views paint with it, and metro's departures board.

mod auto;
mod band;
mod details;
mod facts;
mod grid;
mod groups;
mod header;
mod header_input;
mod list_kind;
mod widths;

pub use band::Band;
pub use details::{THUMBNAIL_MIN, type_fallback};
pub use facts::RowFacts;
pub use header::{ColumnWidth, Header, ShownColumn};
pub use header_input::{Click, HeaderUse, reorder};
pub use list_kind::{ListColumns, ListKind};
pub use widths::arrange;

use super::layout::Layout;
use super::paint::IconCtx;
use super::view_cx::ViewMut;
use filemar_fs::listing::GroupHead;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::metrics as m;
use std::ops::Range;

/// Where the content is on screen in this paint.
#[derive(Clone)]
pub struct Frame {
    pub layout: Layout,
    /// Window position of the content origin.
    pub origin: V2,
    /// Visible part of the content, in content coordinates.
    pub viewport: Rect,
    /// Visible part on screen, without the sticky header.
    pub clip: Rect,
}

impl Frame {
    pub fn screen_rect(&self, r: Rect) -> Rect {
        r.translate(self.origin)
    }
}

/// Cell size of the icon views for an icon of `icon` points.
pub fn icon_cell(icon: f32) -> V2 {
    v2(icon + m::ICON_CELL_EXTRA_WIDTH, icon + m::ICON_CELL_TEXT_HEIGHT)
}

/// What the rows component works with during one paint.
pub struct RowsCx<'v, 'a> {
    /// The list as the views see it: its core and its facts.
    pub vcx: &'v mut ViewMut<'a>,
    /// What the cells show beyond the views' facts.
    pub facts: &'v dyn RowFacts,
    /// The column header the rows are laid out under.
    pub header: &'v mut Header,
    /// The groups of the shown order (the classic details view; `None`: the rows are not grouped).
    pub groups: Option<Groups<'v>>,
}

/// The groups of the shown order: their heads and the first row of each.
#[derive(Clone, Copy)]
pub struct Groups<'a> {
    pub heads: &'a [GroupHead],
    pub starts: &'a [u32],
}

impl Groups<'_> {
    /// The first row of `row`'s group (0 when not grouped).
    pub fn group_start(&self, row: usize) -> usize {
        match self.starts.partition_point(|&first| first as usize <= row) {
            0 => 0,
            g => self.starts[g - 1] as usize,
        }
    }
}

/// How the rows look in this paint.
#[derive(Clone, Copy)]
pub struct RowsStyle {
    /// Icon size in points.
    pub icon: f32,
    /// Every other row is shaded (the setting "alternating row colors", details).
    pub stripes: bool,
}

impl<'v, 'a> RowsCx<'v, 'a> {
    /// The rows of a view, under its own `header`, not grouped.
    pub fn of_view(vcx: &'v mut ViewMut<'a>, header: &'v mut Header) -> Self {
        let facts = vcx.row_facts();
        RowsCx { vcx, facts, header, groups: None }
    }

    /// Paints why the list shows nothing (empty folder, no search results, an error) at the top of `clip`.
    pub fn empty_message(&self, painter: &mut Painter, clip: Rect) {
        self.vcx.empty_message(painter, clip);
    }

    /// Paints the sticky column header: `bar` in window coordinates, `left` = x of the content's left edge.
    pub fn paint_header(&mut self, painter: &mut Painter, bar: Rect, left: f32, pointer: V2) {
        header::paint(self.header, &*self.vcx.core, painter, bar, left, pointer);
    }

    /// Paints the scroll bar along the right edge of the body.
    pub fn paint_scroll_bar(&mut self, painter: &mut Painter, pointer: V2) {
        let core = &mut *self.vcx.core;
        let (body, palette) = (core.viewport().body(), core.palette());
        core.viewport_mut().scroll_mut().paint(painter, body, pointer, palette);
    }

    /// Paints the visible items of the details view (rows with the header's columns, then the group heads) or of a
    /// grid view; returns the visible rows (their media facts are asked for).
    pub fn paint_items(
        &mut self,
        painter: &mut Painter,
        frame: &Frame,
        ic: &mut IconCtx,
        style: RowsStyle,
    ) -> Range<usize> {
        if matches!(frame.layout, Layout::Details { .. }) {
            let rows = details::paint(self, painter, frame, ic, style);
            groups::paint_heads(self, painter, frame, ic);
            rows
        } else {
            grid::paint(self, painter, frame, ic, style.icon)
        }
    }
}
