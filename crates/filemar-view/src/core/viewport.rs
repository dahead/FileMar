//! Where the list was painted: the geometry of the last paint (layout, content origin, body), the scroll state,
//! the drop row of a drag, the focus ring's and the inactive half's look, and the grid's hits and edge scrolling for
//! the classic views (and metro's board).

use crate::layout::{GroupStarts, Layout};
use crate::scroll::ScrollState;
use filemar_core::settings::ModeId;
use filemar_fs::listing::Row;
use filemar_ui_base::geom::{self, Rect, V2};
use filemar_ui_base::theme::metrics as m;
use std::time::Instant;

/// Distance from the list edge in which a drag scrolls the list.
const DRAG_SCROLL_EDGE: f32 = 28.0;

pub struct Viewport {
    /// Geometry of the last paint, for keyboard navigation and the rename field.
    layout: Layout,
    /// Window position of the content origin (scrolled) in the last paint.
    origin: V2,
    /// The list's body in window coordinates (below the header in the details view) in the last paint.
    body: Rect,
    scroll: ScrollState,
    /// Row of the folder item a drag is over (drawn as the drop target).
    drop_row: Option<Row>,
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
            layout: Layout::details(0.0, m::ICON_SMALL, GroupStarts::none()),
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
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
    }

    pub fn origin(&self) -> V2 {
        self.origin
    }

    pub fn set_origin(&mut self, origin: V2) {
        self.origin = origin;
    }

    pub fn body(&self) -> Rect {
        self.body
    }

    pub fn set_body(&mut self, body: Rect) {
        self.body = body;
    }

    pub fn scroll(&self) -> &ScrollState {
        &self.scroll
    }

    pub fn scroll_mut(&mut self) -> &mut ScrollState {
        &mut self.scroll
    }

    pub fn drop_row(&self) -> Option<Row> {
        self.drop_row
    }

    pub fn set_drop_row(&mut self, row: Option<Row>) {
        self.drop_row = row;
    }

    /// The drop row, leaving none.
    pub fn take_drop_row(&mut self) -> Option<Row> {
        self.drop_row.take()
    }

    pub fn inactive(&self) -> bool {
        self.inactive
    }

    pub fn set_inactive(&mut self, inactive: bool) {
        self.inactive = inactive;
    }

    pub fn keyboard_focus(&self) -> bool {
        self.keyboard_focus
    }

    pub fn set_keyboard_focus(&mut self, on: bool) {
        self.keyboard_focus = on;
    }

    pub fn to_content(&self, p: V2) -> V2 {
        p - self.origin
    }

    /// The row of the list's grid (of `len` rows) under window point `p`, not on the scroll bar.
    pub fn grid_row_at(&self, p: V2, len: usize) -> Option<Row> {
        if !self.body.contains(p) || self.scroll.on_bar(p) {
            return None;
        }
        self.grid_hit(p, len)
    }

    /// The row of the list's grid (of `len` rows) at window point `p`; none under the pinned group head, which
    /// covers the rows there.
    pub fn grid_hit(&self, p: V2, len: usize) -> Option<Row> {
        let at = self.to_content(p);
        if self.layout.on_pinned_head(at, self.seen(), len) {
            return None;
        }
        self.layout.hit(at, len)
    }

    /// Scrolls the least needed to show `r` (content coordinates) in the body, below the sticky header.
    pub fn reveal(&mut self, r: Rect) {
        let top = self.seen().top() - self.scroll.offset.y;
        self.scroll.show(r, top);
    }

    /// The body in content coordinates in the last paint: the visible part without the sticky header.
    pub fn seen(&self) -> Rect {
        self.body.translate(V2::ZERO - self.origin)
    }

    /// Window position of the grid's top left corner (with the details' header) in the last paint.
    pub fn grid_origin(&self, mode: ModeId) -> V2 {
        let header = mode.classic().is_some_and(|c| c.shows_columns());
        let top = if header { m::LIST_HEADER_HEIGHT } else { 0.0 };
        geom::v2(self.body.left(), self.body.top() - top)
    }

    /// Below the start of row `row` in the list's grid, if it is in view.
    pub fn row_anchor(&self, row: Row) -> Option<V2> {
        let rect = self.layout.item_rect(row).translate(self.origin);
        let at = geom::v2(rect.left() + 24.0, rect.bottom());
        self.body.contains(at).then_some(at)
    }

    /// Scrolls the list while a drag is near its top or bottom edge, faster nearer the edge.
    pub fn drag_scroll(&mut self, p: V2) {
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
    pub fn take_scratch(&mut self) -> String {
        std::mem::take(&mut self.scratch)
    }

    pub fn put_scratch(&mut self, scratch: String) {
        self.scratch = scratch;
    }
}
