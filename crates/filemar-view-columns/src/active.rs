//! The active column: the tab's folder as the list's own rows. The rows are the details view's with only the name
//! column, laid out without a column header, in the column's rectangle of the strip; so the list's selection, cursor,
//! rename (F2), rubber band, drag and drop, icons, tags, cut items and the groups of "Group by" with their heads work
//! on it as in the details view. What the
//! mouse does on it goes to the list's own rows. A folder's row ends in a small arrow.

use crate::theme as tc;
use filemar_core::settings::ColumnId;
use filemar_fs::listing::{ItemIx, row_of};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::metrics as m;
use filemar_view::columns;
use filemar_view::layout::Layout;
use filemar_view::paint::IconCtx;
use filemar_view::rows::{Frame, Header, RowsCx, RowsStyle, ShownColumn};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_mouse::RowsMove;
use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent};

/// Where the pointer is, and whether it is over the view.
#[derive(Clone, Copy)]
pub(crate) struct Pointer {
    pub(crate) at: V2,
    pub(crate) over: bool,
}

/// What the active column's paint needs besides the list.
#[derive(Clone, Copy)]
pub(crate) struct ActiveFrame {
    /// The column in window coordinates (it may reach out of the view).
    pub(crate) column: Rect,
    /// The whole view: what of the column lies in it is the list's body.
    pub(crate) view: Rect,
    /// The size of the rows' icons.
    pub(crate) icon: f32,
    pub(crate) pointer: Pointer,
}

#[derive(Default)]
pub(crate) struct ActiveColumn {
    /// The column in window coordinates in the last paint.
    rect: Rect,
    /// The size of its rows' icons in the last paint.
    icon: f32,
    /// A button went down on it: its moves and release go to the list's own rows.
    pressed: bool,
    /// The name column the rows are laid out in, set in each paint.
    header: Header,
}

impl ActiveColumn {
    /// Whether the column holds window point `p`.
    pub(crate) fn holds(&self, p: V2) -> bool {
        self.rect.contains(p)
    }

    /// Whether a button is held that went down on the column.
    pub(crate) fn pressed(&self) -> bool {
        self.pressed
    }

    /// Paints the column: its ground, the list's rows and groups' heads, the folders' arrows, the rubber band, the list's message
    /// for an empty folder and the scroll bar.
    pub(crate) fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        pt: &mut Painter,
        ic: &mut IconCtx,
        ActiveFrame { column, view, icon, pointer: Pointer { at: pointer, over } }: ActiveFrame,
    ) {
        (self.rect, self.icon) = (column.intersect(view), icon);
        let p = vcx.core.palette();
        let whole = Rect::from_min_max(column.min, v2(column.right() - tc::DIVIDER, column.bottom()));
        let body = whole.intersect(view);
        let row_h = tc::row_height(icon);
        let width = (whole.width() - 2.0 * m::LIST_MARGIN).max(0.0);
        let name = (width - tc::ARROW_ROOM).max(0.0);
        let cols = &mut self.header.cols;
        cols.clear();
        cols.push(ShownColumn { column: ColumnId::NAME, spec: &columns::NAME, x: 0.0, width: name });
        // No column header: the rows start below the column's margin.
        let top = m::LIST_MARGIN;
        let layout = Layout::Details { row_h, top, width, groups: vcx.group_starts() };
        let core = &mut *vcx.core;
        let n = core.shown().view().len();
        core.viewport_mut().scroll_mut().update(layout.content_size(n, body.size()), body.size());
        if let Some(item) = core.viewport_mut().scroll_mut().to_item.take()
            && let Some(row) = row_of(core.shown().view(), item)
        {
            core.viewport_mut().scroll_mut().show(layout.reveal_rect(row), top);
        }
        let origin = whole.min - core.viewport().scroll().offset;
        core.viewport_mut().set_origin(origin);
        core.viewport_mut().set_layout(layout.clone());
        core.viewport_mut().set_body(body);
        if core.pointer().band.is_none() {
            let on = over && body.contains(pointer) && !core.viewport().scroll().on_bar(pointer);
            core.pointer_mut().hovered = if on { core.viewport().grid_hit(pointer, n) } else { None };
            core.pointer_mut().group = if over { core.group_hit(pointer) } else { None };
        }
        let viewport = Rect::from_min_size(core.viewport().scroll().offset, body.size());
        let frame = Frame { layout, origin, viewport, clip: body, ground: tc::active_ground(p) };
        pt.rect(body, 0.0, tc::active_ground(p));
        pt.rect(Rect::from_min_max(v2(whole.right(), column.top()), column.max), 0.0, p.divider);
        let style = RowsStyle { icon, stripes: false, sheet: None };
        let mut rows = RowsCx::of_view(vcx, &mut self.header);
        let shown = pt.clipped(body, |pt| rows.paint_items(pt, &frame, ic, style));
        pt.clipped(body, |pt| {
            for row in shown {
                let core = &*rows.vcx.core;
                if core.listing().item(core.shown().view()[row]).is_dir() {
                    arrow(pt, frame.screen_rect(frame.layout.item_rect(row)), p.text_tertiary);
                }
            }
        });
        rows.paint_band(pt, &frame);
        rows.empty_message(pt, body);
        rows.paint_scroll_bar(pt, pointer, filemar_view::scroll::IdleBar::Hidden);
    }

    /// A button went down on the column: the list's rows get it.
    pub(crate) fn press(&mut self, e: &MouseDownEvent) {
        self.pressed = e.button == MouseButton::Left;
    }

    /// The pointer moved: the list's rows follow it while a press on the column is held or it is over the column;
    /// `None`: it is not the column's.
    pub(crate) fn mouse_move(&mut self, e: &MouseMoveEvent, over: bool) -> Option<RowsMove> {
        let left = e.pressed_button == Some(MouseButton::Left);
        if self.pressed {
            self.pressed = left;
            return Some(RowsMove::Move { left });
        }
        (over && self.holds(V2::from_point(e.position))).then_some(RowsMove::Move { left: false })
    }

    /// The left button went up; returns whether it went down on the column (the list's rows get the release then).
    pub(crate) fn release(&mut self) -> bool {
        std::mem::take(&mut self.pressed)
    }

    /// Where the rename field over `item` goes: over its name in the column (`None`: the item is not shown).
    pub(crate) fn rename_rect(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Rect> {
        let row = row_of(vcx.core.shown().view(), item)?;
        let item = vcx.core.viewport().layout().item_rect(row).translate(vcx.core.viewport().origin());
        let ShownColumn { x, width: w, .. } = self.header.column(ColumnId::NAME)?;
        let left = item.left() + x + m::CELL_PAD + self.icon + m::ICON_GAP;
        Some(name_field(left, item.left() + x + w, item.center().y))
    }
}

/// The rename field over a name that starts at `left` and has room up to `right`, in a row whose middle is at `cy`.
pub(crate) fn name_field(left: f32, right: f32, cy: f32) -> Rect {
    let h = m::LIST_ROW_HEIGHT - 4.0;
    Rect::from_min_max(v2(left - 4.0, cy - h / 2.0), v2(right - 4.0, cy + h / 2.0))
}

/// The arrow at the right end of a folder's row `row` (window coordinates), pointing to the column its folder opens
/// in.
pub(crate) fn arrow(pt: &mut Painter, row: Rect, color: gpui::Rgba) {
    let c = v2(row.right() - tc::ARROW_PAD - tc::ARROW / 2.0, row.center().y);
    let points = [c + v2(-1.5, -3.5), c + v2(2.0, 0.0), c + v2(-1.5, 3.5)];
    pt.polyline(&points, tc::ARROW_LINE, color);
}
