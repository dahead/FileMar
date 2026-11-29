//! Where the list was painted: the geometry of the last paint (layout, content origin, body), the scroll state,
//! the drop row of a drag, the focus ring's and the inactive half's look, and the grid's hits and edge scrolling for
//! the classic views (and metro's board).

use crate::list::geom::{self, Rect, V2};
use crate::list::layout::Layout;
use crate::list::scroll::ScrollState;
use crate::theme::metrics as m;
use filemar_core::settings::ViewMode;
use std::sync::Arc;
use std::time::Instant;

/// Distance from the list edge in which a drag scrolls the list.
const DRAG_SCROLL_EDGE: f32 = 28.0;

pub(in crate::list) struct Viewport {
    /// Geometry of the last paint, for keyboard navigation and the rename field.
    layout: Layout,
    /// Window position of the content origin (scrolled) in the last paint.
    origin: V2,
    /// The list's body in window coordinates (below the header in the details view) in the last paint.
    body: Rect,
    scroll: ScrollState,
    /// Row of the folder item a drag is over (drawn as the drop target).
    drop_row: Option<usize>,
    /// Time of the last edge-scroll step of a drag over the list.
    drag_tick: Option<Instant>,
    /// The other half of the shown split view: its selection is drawn in the inactive (gray) color.
    inactive: bool,
    /// The keyboard was used last: show the focus ring on the cursor item.
    keyboard_focus: bool,
    /// Scratch buffer for formatting cells, kept across frames.
    scratch: String,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            layout: Layout::details(0.0, m::ICON_SMALL, Arc::from(Vec::new())),
            origin: V2::ZERO,
            body: Rect::default(),
            scroll: ScrollState::default(),
            drop_row: None,
            drag_tick: None,
            inactive: false,
            keyboard_focus: false,
            scratch: String::new(),
        }
    }
}

impl Viewport {
    pub(in crate::list) fn layout(&self) -> &Layout {
        &self.layout
    }

    pub(in crate::list) fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
    }

    pub(in crate::list) fn origin(&self) -> V2 {
        self.origin
    }

    pub(in crate::list) fn set_origin(&mut self, origin: V2) {
        self.origin = origin;
    }

    pub(in crate::list) fn body(&self) -> Rect {
        self.body
    }

    pub(in crate::list) fn set_body(&mut self, body: Rect) {
        self.body = body;
    }

    pub(in crate::list) fn scroll(&self) -> &ScrollState {
        &self.scroll
    }

    pub(in crate::list) fn scroll_mut(&mut self) -> &mut ScrollState {
        &mut self.scroll
    }

    pub(in crate::list) fn drop_row(&self) -> Option<usize> {
        self.drop_row
    }

    pub(in crate::list) fn set_drop_row(&mut self, row: Option<usize>) {
        self.drop_row = row;
    }

    /// The drop row, leaving none.
    pub(in crate::list) fn take_drop_row(&mut self) -> Option<usize> {
        self.drop_row.take()
    }

    pub(in crate::list) fn inactive(&self) -> bool {
        self.inactive
    }

    pub(in crate::list) fn set_inactive(&mut self, inactive: bool) {
        self.inactive = inactive;
    }

    pub(in crate::list) fn keyboard_focus(&self) -> bool {
        self.keyboard_focus
    }

    pub(in crate::list) fn set_keyboard_focus(&mut self, on: bool) {
        self.keyboard_focus = on;
    }

    pub(in crate::list) fn to_content(&self, p: V2) -> V2 {
        p - self.origin
    }

    /// The row of the list's grid (of `len` rows) under window point `p`, not on the scroll bar.
    pub(in crate::list) fn grid_row_at(&self, p: V2, len: usize) -> Option<usize> {
        if !self.body.contains(p) || self.scroll.on_bar(p) {
            return None;
        }
        self.grid_hit(p, len)
    }

    /// The row of the list's grid (of `len` rows) at window point `p`.
    pub(in crate::list) fn grid_hit(&self, p: V2, len: usize) -> Option<usize> {
        self.layout.hit(self.to_content(p), len)
    }

    /// Window position of the grid's top left corner (with the details' header) in the last paint.
    pub(in crate::list) fn grid_origin(&self, mode: ViewMode) -> (f32, f32) {
        let top = if mode == ViewMode::Details { m::LIST_HEADER_HEIGHT } else { 0.0 };
        (self.body.left(), self.body.top() - top)
    }

    /// Below the start of row `row` in the list's grid, if it is in view.
    pub(in crate::list) fn row_anchor(&self, row: usize) -> Option<V2> {
        let rect = self.layout.item_rect(row).translate(self.origin);
        let at = geom::v2(rect.left() + 24.0, rect.bottom());
        self.body.contains(at).then_some(at)
    }

    /// Scrolls the list while a drag is near its top or bottom edge, faster nearer the edge.
    pub(in crate::list) fn drag_scroll(&mut self, p: V2) {
        let now = Instant::now();
        let dt = self.drag_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.drag_tick = Some(now);
        let clip = self.body;
        let speed = |depth: f32| (1.0 - depth / DRAG_SCROLL_EDGE).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
        let mut delta = V2::ZERO;
        if p.y < clip.top() + DRAG_SCROLL_EDGE {
            delta.y = speed(p.y - clip.top());
        } else if p.y > clip.bottom() - DRAG_SCROLL_EDGE {
            delta.y = -speed(clip.bottom() - p.y);
        }
        if delta != V2::ZERO {
            let before = self.scroll.offset;
            self.scroll.by(delta);
            self.origin = self.origin - (self.scroll.offset - before);
        }
    }

    /// The cell-formatting buffer, taken while a cell is formatted and painted (the list is borrowed meanwhile).
    pub(in crate::list) fn take_scratch(&mut self) -> String {
        std::mem::take(&mut self.scratch)
    }

    pub(in crate::list) fn put_scratch(&mut self, scratch: String) {
        self.scratch = scratch;
    }
}
