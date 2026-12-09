//! The departures board along the right edge of the metro map: the tab's own items in the list's order (sort, folders
//! first or last, filter and hidden items apply) under a dark title band naming the tab's folder in warm yellow
//! letters, like a station's board. Its rows are the details view's rows in two columns (name and size) and it is the
//! list itself: the list's selection, cursor, rename (F2), rubber band, drag and drop, icons, tags, cut items and
//! alternating rows work on it as in the details view, and a subfolder of the tab's folder is both a row and a
//! station below "YOU", selected together. Dragging the divider at its left edge changes its width (a setting); a
//! view narrower than `theme::metro::BOARD_VIEW_MIN` leaves the board out. Tab and Shift+Tab move the keyboard
//! between map and board.

use super::paint::MapFrame;
use crate::model::StationId;
use crate::theme::{self as tm, MetroColors};
use filemar_core::settings::ColumnId;
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::Row;
use filemar_fs::listing::row_of;
use filemar_fs::tree::NodeId;
use filemar_i18n::t;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use filemar_view::columns;
use filemar_view::core::ListCore;
use filemar_view::layout::Layout;
use filemar_view::paint::IconCtx;
use filemar_view::rows::{Frame, Header, RowsCx, RowsStyle, ShownColumn};
use filemar_view::scroll;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::with_icons;
use filemar_view::view_mouse::{PressTo, RowsMove};
use filemar_view::view_parts::Hover;
use gpui::App;
use gpui::{CursorStyle, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, ScrollWheelEvent, Window};

/// Opacity of the title's first line ("Departures").
const KICKER: f32 = 0.7;

/// The divider being dragged: the pointer's x and the board's width at the press.
#[derive(Clone, Copy)]
struct Resize {
    x: f32,
    width: f32,
}

/// Where the pointer is, and whether it is over the view.
#[derive(Clone, Copy)]
struct Pointer {
    at: V2,
    over: bool,
}

#[derive(Default)]
pub(super) struct Board {
    /// The whole board (title band included) and its rows' area in window coordinates, in the last paint (`None`:
    /// not shown).
    pub(crate) rect: Option<Rect>,
    pub(crate) body: Rect,
    /// The divider is dragged, and the width the board has now (it reaches the settings on release).
    resize: Option<Resize>,
    live: Option<f32>,
    /// The left button went down on the board: its moves and release go to the list's own handling.
    pub(crate) pressed: bool,
    /// The keyboard is on the board (Tab), not on the map.
    pub(crate) focus: bool,
    /// The whole view (map and board) in window coordinates.
    whole: Rect,
    /// The board's columns (name and size), laid out in each paint.
    pub(super) header: Header,
}

impl Board {
    pub(super) fn whole(&self) -> Rect {
        self.whole
    }

    pub(super) fn set_whole(&mut self, whole: Rect) {
        self.whole = whole;
    }

    /// The pointer belongs to the board (a press on it or on its divider is held).
    pub(super) fn busy(&self) -> bool {
        self.pressed || self.resize.is_some()
    }

    /// Whether the keyboard is on the shown board.
    pub(super) fn has_keys(&self) -> bool {
        self.focus && self.rect.is_some()
    }

    /// Splits the view `whole` into the map and the board at the right (as wide as `setting`, `None`: the
    /// default); returns the map's area.
    pub(super) fn split(&mut self, whole: Rect, setting: Option<f32>) -> Rect {
        if whole.width() < tm::BOARD_VIEW_MIN {
            self.rect = None;
            return whole;
        }
        let want = self.live.or(setting).unwrap_or(tm::BOARD_WIDTH);
        let width = want.clamp(tm::BOARD_MIN, (whole.width() * tm::BOARD_SHARE_MAX).max(tm::BOARD_MIN));
        let board = Rect::from_min_max(v2(whole.right() - width, whole.top()), whole.max);
        self.rect = Some(board);
        Rect::from_min_max(whole.min, v2(board.left(), whole.bottom()))
    }

    /// Whether `p` is on the board's divider (or the divider is dragged).
    pub(super) fn on_divider(&self, p: V2) -> bool {
        self.resize.is_some()
            || self.rect.is_some_and(|r| (p.x - r.left()).abs() <= tm::BOARD_GRIP && p.y >= r.top() && p.y < r.bottom())
    }

    /// Whether the board's rows hold window point `p`.
    pub(super) fn holds(&self, p: V2) -> bool {
        self.rect.is_some() && self.body.contains(p)
    }

    /// The row of the board under window point `p`.
    pub(super) fn row_at(&self, core: &ListCore, p: V2) -> Option<Row> {
        if !self.holds(p) || core.viewport().scroll().on_bar(p) {
            return None;
        }
        core.viewport().layout().hit(p - core.viewport().origin(), core.shown().view().len())
    }
}

impl Board {
    /// The rest of a metro frame after the map was painted (`frame`: what it left): the board beside it.
    pub(super) fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        frame: MapFrame,
        hitbox: &Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let stripes = vcx.host().settings(cx).list.alternating_rows;
        let pointer = V2::from_point(window.mouse_position());
        let over = hitbox.is_hovered(window);
        let (scale, list) = (window.scale_factor(), vcx.core.list_id());
        with_icons(vcx.host(), cx, |icons, cx| {
            let mut pt = Painter::new(window, cx);
            let mut ic = IconCtx { icons, scale, thumbnails: false, palette: vcx.core.palette() };
            self.paint_rows(vcx, &mut pt, &mut ic, &frame.colors, Pointer { at: pointer, over }, stripes);
            if ic.icons.take_missed() {
                ic.icons.wait(list);
            }
        });
        if frame.tip != frame.old_tip || vcx.core.pointer().tip.map(|t| t.1) != frame.old_list_tip {
            vcx.notify(); // the tooltip target moved (render places it)
        }
        if self.on_divider(pointer) {
            window.set_cursor_style(CursorStyle::ResizeLeftRight, hitbox);
        }
        if frame.moving || (self.pressed && vcx.core.band_autoscroll()) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }

    /// Paints the board: the list's rows in the details view's look, in a name and a size column of its own header,
    /// below the title band.
    fn paint_rows(
        &mut self,
        vcx: &mut ViewMut<'_>,
        pt: &mut Painter,
        ic: &mut IconCtx,
        c: &MetroColors,
        Pointer { at: pointer, over }: Pointer,
        stripes: bool,
    ) {
        let Some(board) = self.rect else {
            vcx.core.viewport_mut().scroll_mut().to_item = None;
            return;
        };
        let p = vcx.core.palette();
        let icon = m::ICON_SMALL;
        let row_h = (icon + m::ZOOM_ROW_PAD).max(m::LIST_ROW_HEIGHT);
        let width = (board.width() - 2.0 * m::LIST_MARGIN - scroll::BAR).max(0.0);
        let size = tm::BOARD_SIZE_COLUMN.min(width / 2.0);
        let cols = &mut self.header.cols;
        cols.clear();
        cols.extend([
            ShownColumn { column: ColumnId::NAME, spec: &columns::NAME, x: 0.0, width: width - size },
            ShownColumn { column: ColumnId::SIZE, spec: &columns::SIZE, x: width - size, width: size },
        ]);
        let layout = Layout::Details { row_h, top: tm::BOARD_TITLE, width, groups: Default::default() };
        let core = &mut *vcx.core;
        let n = core.shown().view().len();
        core.viewport_mut().scroll_mut().update(layout.content_size(n, board.size()), board.size());
        if let Some(item) = core.viewport_mut().scroll_mut().to_item.take()
            && let Some(row) = row_of(core.shown().view(), item)
        {
            core.viewport_mut().scroll_mut().show(layout.item_rect(row), tm::BOARD_TITLE);
        }
        let origin = board.min - core.viewport().scroll().offset;
        core.viewport_mut().set_origin(origin);
        core.viewport_mut().set_layout(layout.clone());
        let body = Rect::from_min_max(v2(board.left(), board.top() + tm::BOARD_TITLE), board.max);
        core.viewport_mut().set_body(body);
        self.body = body;
        if core.pointer().band.is_none() {
            let on = over && body.contains(pointer) && !core.viewport().scroll().on_bar(pointer);
            let on = on && !self.on_divider(pointer);
            core.pointer_mut().hovered = if on { layout.hit(pointer - core.viewport().origin(), n) } else { None };
        }
        let viewport = Rect::from_min_size(core.viewport().scroll().offset, board.size());
        let frame = Frame { layout, origin: core.viewport().origin(), viewport, clip: body };
        pt.rect(board, 0.0, p.content);
        // The focus ring shows where the keyboard is: on the board or on the map.
        let keyboard = core.viewport().keyboard_focus();
        core.viewport_mut().set_keyboard_focus(keyboard && self.focus);
        let style = RowsStyle { icon, stripes };
        let mut rows = RowsCx::of_view(vcx, &mut self.header);
        pt.clipped(body, |pt| rows.paint_items(pt, &frame, ic, style));
        rows.vcx.core.viewport_mut().set_keyboard_focus(keyboard);
        rows.paint_band(pt, &frame);
        rows.empty_message(pt, body);
        rows.paint_scroll_bar(pt, pointer);
        paint_title(vcx.core.folder(), pt, c, board);
        pt.rect(Rect::from_min_size(board.min, v2(1.0, board.height())), 0.0, c.divider);
    }
}

/// The title band: "Departures" above the tab's `folder` with an orange "YOU" dot before it.
fn paint_title(folder: &std::path::Path, pt: &mut Painter, c: &MetroColors, board: Rect) {
    let band = Rect::from_min_size(board.min, v2(board.width(), tm::BOARD_TITLE));
    pt.rect(band, 0.0, c.board);
    let (small, big) = (pt.line_height(Size::Small), pt.line_height(Size::Map));
    let top = band.top() + (band.height() - small - big) / 2.0;
    let dot = v2(band.left() + m::CELL_PAD + tm::STOP_RADIUS, top + small + big / 2.0);
    pt.outlined(
        Rect::from_center_size(dot, v2(2.0 * tm::STOP_RADIUS, 2.0 * tm::STOP_RADIUS)),
        tm::STOP_RADIUS,
        c.you,
        tm::YOU_RING,
        c.station,
    );
    let left = dot.x + tm::STOP_RADIUS + tm::LABEL_GAP;
    let kicker = pt.shape(t("metro.departures"), Size::Small, faded(c.board_text, KICKER));
    pt.line(&kicker, left, top + small / 2.0, Size::Small);
    let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy();
    let max = (band.right() - m::CELL_PAD - left).max(0.0);
    let (line, _) = pt.name_line_in(&name, Size::Map, c.board_text, max);
    pt.line(&line, left, dot.y, Size::Map);
}

/// What the board made of a pointer move.
pub(super) enum BoardMove {
    /// Not the board's: the map's.
    Map,
    /// The board keeps it (its divider is dragged).
    Kept,
    /// The list's rows get it.
    Rows(RowsMove),
}

/// What the board made of the left button going up.
pub(super) enum BoardRelease {
    /// Not the board's: the map's.
    Map,
    /// The board keeps it (a drag of its divider ended).
    Kept,
    /// The list's rows get it.
    Rows,
}

/// The board's mouse, asked before the map's: what lands on the board goes to the list's own rows.
impl Board {
    /// A button went down: on the divider (Left) the board takes it, on the board the list's rows do (the map then
    /// lets its picks and hover go); `None`: the map's.
    pub(super) fn press(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent) -> Option<PressTo> {
        let p = V2::from_point(e.position);
        let board = self.rect?;
        if e.button == MouseButton::Left && self.on_divider(p) {
            self.resize = Some(Resize { x: p.x, width: board.width() });
            vcx.notify();
            return Some(PressTo::Taken);
        }
        if !board.contains(p) {
            return None;
        }
        self.focus = true;
        self.pressed = e.button == MouseButton::Left;
        vcx.notify();
        Some(PressTo::Rows)
    }

    /// The pointer moved: the board takes it while its divider is dragged, a press is held on it or it is over it
    /// (`hover`: the map's station under the pointer, which goes then); else it is the map's.
    pub(super) fn mouse_move(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &MouseMoveEvent,
        over: bool,
        hover: &mut Hover<StationId, NodeId>,
        cx: &mut App,
    ) -> BoardMove {
        let p = V2::from_point(e.position);
        let left = e.pressed_button == Some(MouseButton::Left);
        let on_divider = self.on_divider(p);
        if let Some(Resize { x, width }) = self.resize {
            if left {
                self.live = Some(width - (p.x - x));
                vcx.notify();
            } else {
                self.resized(vcx, cx);
            }
            return BoardMove::Kept;
        }
        if self.pressed {
            self.pressed = left;
            return BoardMove::Rows(RowsMove::Move { left });
        }
        if over && (self.rect.is_some_and(|r| r.contains(p)) || on_divider) {
            if hover.take_hovered().is_some() {
                vcx.notify();
            }
            vcx.notify(); // the divider's cursor
            return BoardMove::Rows(RowsMove::Move { left: false });
        }
        if vcx.core.pointer_mut().hovered.take().is_some() {
            vcx.notify();
        }
        BoardMove::Map
    }

    /// The left button went up: the board keeps it after a drag of its divider, hands it to the list's rows after a
    /// press on them; else it is the map's.
    pub(super) fn release(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) -> BoardRelease {
        if self.resize.is_some() {
            self.resized(vcx, cx);
            return BoardRelease::Kept;
        }
        if std::mem::take(&mut self.pressed) { BoardRelease::Rows } else { BoardRelease::Map }
    }

    /// The divider was let go: the board's width as shown goes into the settings.
    fn resized(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.resize = None;
        let Some(width) = self.live.take().and(self.rect.map(|r| r.width())) else { return };
        vcx.host().change_views(cx, &mut |views| {
            let changed = crate::PREFS.get(views).board_width.is_none_or(|w| (w - width).abs() > 0.5);
            changed && crate::PREFS.change(views, |p| p.board_width = Some(width))
        });
        vcx.notify();
    }

    /// The wheel over the board scrolls its rows (`Some(true)`; Ctrl does nothing there); `None`: not over it.
    pub(super) fn wheel(&self, e: &ScrollWheelEvent) -> Option<bool> {
        let over = self.rect.is_some_and(|r| r.contains(V2::from_point(e.position)));
        over.then_some(!(e.modifiers.control || e.modifiers.platform))
    }

    /// Where the rename field over `item` goes: over its name on the board (`None` without the board).
    pub(super) fn rename_rect(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Rect> {
        self.rect?;
        let row = row_of(vcx.core.shown().view(), item)?;
        let item = vcx.core.viewport().layout().item_rect(row).translate(vcx.core.viewport().origin());
        let ShownColumn { x, width: w, .. } = self.header.column(ColumnId::NAME)?;
        let left = item.left() + x + m::CELL_PAD + m::ICON_SMALL + m::ICON_GAP - 4.0;
        let (h, cy) = (m::LIST_ROW_HEIGHT - 4.0, item.center().y);
        Some(Rect::from_min_max(v2(left, cy - h / 2.0), v2(item.left() + x + w - 4.0, cy + h / 2.0)))
    }
}
