//! The departures board along the right edge of the metro map: the tab's own items in the list's order (sort, folders
//! first or last, filter and hidden items apply) under a dark title band naming the tab's folder in warm yellow
//! letters, like a station's board. Its rows are the details view's rows in two columns (name and size) and it is the
//! list itself: the list's selection, cursor, rename (F2), rubber band, drag and drop, icons, tags, cut items and
//! alternating rows work on it as in the details view, and a subfolder of the tab's folder is both a row and a
//! station below "YOU", selected together. Dragging the divider at its left edge changes its width (a setting); a
//! view narrower than `theme::metro::BOARD_VIEW_MIN` leaves the board out. Tab and Shift+Tab move the keyboard
//! between map and board.

use super::super::canvas::Frame;
use super::super::core::ListCore;
use super::super::details;
use super::super::geom::{Rect, V2, v2};
use super::super::layout::Layout;
use super::super::paint::IconCtx;
use super::super::text::{Painter, Size, faded};
use super::super::{FileList, scroll};
use super::paint::MapFrame;
use crate::icons::Icons;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::theme::metro::{self as tm, MetroColors};
use filemar_core::settings::Column;
use filemar_fs::listing::row_of;
use filemar_i18n::t;
use gpui::{
    BorrowAppContext as _, Context, CursorStyle, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, ScrollWheelEvent,
    Window,
};

/// Opacity of the title's first line ("Departures").
const KICKER: f32 = 0.7;
/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;

#[derive(Default)]
pub(super) struct Board {
    /// The whole board (title band included) and its rows' area in window coordinates, in the last paint (`None`:
    /// not shown).
    pub(crate) rect: Option<Rect>,
    pub(crate) body: Rect,
    /// The divider is dragged: the pointer's x and the board's width at the press, and the width it has now (it
    /// reaches the settings on release).
    resize: Option<(f32, f32)>,
    live: Option<f32>,
    /// The left button went down on the board: its moves and release go to the list's own handling.
    pub(crate) pressed: bool,
    /// The keyboard is on the board (Tab), not on the map.
    pub(crate) focus: bool,
    /// The whole view (map and board) in window coordinates.
    whole: Rect,
    /// What the map painted leaves for the board, which the list paints after it.
    frame: Option<MapFrame>,
}

impl Board {
    pub(super) fn whole(&self) -> Rect {
        self.whole
    }

    pub(super) fn set_whole(&mut self, whole: Rect) {
        self.whole = whole;
    }

    /// The map was painted: the board is painted after it with what it left.
    pub(super) fn set_frame(&mut self, frame: MapFrame) {
        self.frame = Some(frame);
    }

    /// The pointer belongs to the board (a press on it or on its divider is held).
    pub(super) fn busy(&self) -> bool {
        self.pressed || self.resize.is_some()
    }

    /// Whether the keyboard is on the shown board.
    pub(super) fn has_keys(&self) -> bool {
        self.focus && self.rect.is_some()
    }

    /// Splits the view `whole` into the map and the board at the right (as wide as `setting`, 0: the default);
    /// returns the map's area.
    pub(super) fn split(&mut self, whole: Rect, setting: f32) -> Rect {
        if whole.width() < tm::BOARD_VIEW_MIN {
            self.rect = None;
            return whole;
        }
        let want = self.live.unwrap_or(if setting > 0.0 { setting } else { tm::BOARD_WIDTH });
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
    pub(super) fn row_at(&self, core: &ListCore, p: V2) -> Option<usize> {
        if !self.holds(p) || core.viewport().scroll().on_bar(p) {
            return None;
        }
        core.viewport().layout().hit(p - core.viewport().origin(), core.shown().view().len())
    }
}

impl FileList {
    /// The rest of a metro frame after the view painted the map: the board beside it. The list paints it, not the
    /// view, as it is the details view's rows, whose painting needs the whole list.
    pub(in crate::list) fn paint_metro_board_frame(
        &mut self,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = self.views.metro.board.frame.take() else { return };
        let stripes = Shared::get(cx).settings().alternating_rows;
        let pointer = V2::from_point(window.mouse_position());
        let over = hitbox.is_hovered(window);
        let (scale, this) = (window.scale_factor(), cx.entity().downgrade());
        cx.update_global::<Icons, _>(|icons, cx| {
            let mut pt = Painter::new(window, cx);
            let mut ic = IconCtx { icons, scale, thumbnails: false, palette: self.core.palette() };
            self.paint_metro_board(&mut pt, &mut ic, &frame.colors, pointer, over, stripes);
            if ic.icons.take_missed() {
                ic.icons.wait(this.entity_id());
            }
        });
        let tip = self.views.metro.tip_node();
        if tip != frame.old_tip || self.core.pointer().tip.map(|t| t.1) != frame.old_list_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if self.views.metro.board.on_divider(pointer) {
            window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
        }
        if frame.moving || (self.views.metro.board.pressed && self.band_autoscroll()) {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// Paints the board: the list's rows in the details view's look below the title band.
    pub(super) fn paint_metro_board(
        &mut self,
        pt: &mut Painter,
        ic: &mut IconCtx,
        c: &MetroColors,
        pointer: V2,
        over: bool,
        stripes: bool,
    ) {
        let Some(board) = self.views.metro.board.rect else {
            self.core.viewport_mut().scroll_mut().to_item = None;
            return;
        };
        let p = self.core.palette();
        let icon = m::ICON_SMALL;
        let row_h = (icon + m::ZOOM_ROW_PAD).max(m::LIST_ROW_HEIGHT);
        let width = (board.width() - 2.0 * m::LIST_MARGIN - scroll::BAR).max(0.0);
        let size = tm::BOARD_SIZE_COLUMN.min(width / 2.0);
        self.views.classic.header.cols.clear();
        self.views.classic.header.cols.extend([(Column::Name, 0.0, width - size), (Column::Size, width - size, size)]);
        self.views.classic.header.bar = Rect::default();
        let layout = Layout::Details { row_h, top: tm::BOARD_TITLE, width, groups: Default::default() };
        let n = self.core.shown().view().len();
        self.core.viewport_mut().scroll_mut().update(layout.content_size(n, board.size()), board.size());
        if let Some(item) = self.core.viewport_mut().scroll_mut().to_item.take()
            && let Some(row) = row_of(self.core.shown().view(), item)
        {
            self.core.viewport_mut().scroll_mut().show(layout.item_rect(row), tm::BOARD_TITLE);
        }
        let origin = board.min - self.core.viewport().scroll().offset;
        self.core.viewport_mut().set_origin(origin);
        self.core.viewport_mut().set_layout(layout.clone());
        self.rename.drop_if_lost(self.core.shown().view());
        let body = Rect::from_min_max(v2(board.left(), board.top() + tm::BOARD_TITLE), board.max);
        self.core.viewport_mut().set_body(body);
        self.views.metro.board.body = body;
        if self.core.pointer().band.is_none() {
            let on = over
                && body.contains(pointer)
                && !self.core.viewport().scroll().on_bar(pointer)
                && !self.views.metro.board.on_divider(pointer);
            self.core.pointer_mut().hovered =
                if on { layout.hit(pointer - self.core.viewport().origin(), n) } else { None };
        }
        let viewport = Rect::from_min_size(self.core.viewport().scroll().offset, board.size());
        let frame = Frame { layout, origin: self.core.viewport().origin(), viewport, clip: body };
        pt.rect(board, 0.0, p.content);
        // The focus ring shows where the keyboard is: on the board or on the map.
        let keyboard = self.core.viewport().keyboard_focus();
        self.core.viewport_mut().set_keyboard_focus(keyboard && self.views.metro.board.focus);
        pt.clipped(body, |pt| details::paint(self, pt, &frame, ic, icon, stripes));
        self.core.viewport_mut().set_keyboard_focus(keyboard);
        self.paint_band(pt, &frame);
        self.paint_metro_board_title(pt, c, board);
        self.empty_message(pt, body);
        self.core.viewport_mut().scroll_mut().paint(pt, body, pointer, p);
        pt.rect(Rect::from_min_size(board.min, v2(1.0, board.height())), 0.0, c.divider);
    }

    /// The title band: "Departures" above the tab's folder with an orange "YOU" dot before it.
    fn paint_metro_board_title(&self, pt: &mut Painter, c: &MetroColors, board: Rect) {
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
        let name = self.core.folder().file_name().unwrap_or(self.core.folder().as_os_str()).to_string_lossy();
        let max = (band.right() - m::CELL_PAD - left).max(0.0);
        let (line, _) = pt.name_line_in(&name, Size::Map, c.board_text, max);
        pt.line(&line, left, dot.y, Size::Map);
    }

    /// A button went down on the board or its divider; returns whether the board took it.
    pub(super) fn metro_board_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let p = V2::from_point(e.position);
        let Some(board) = self.views.metro.board.rect else { return false };
        if e.button == MouseButton::Left && self.views.metro.board.on_divider(p) {
            self.views.metro.board.resize = Some((p.x, board.width()));
            return true;
        }
        if !board.contains(p) {
            return false;
        }
        let mt = &mut *self.views.metro;
        mt.stations.clear_picked();
        mt.hover.set_hovered(None);
        mt.board.focus = true;
        mt.board.pressed = e.button == MouseButton::Left;
        self.mouse_down(e.button, p, e.modifiers, e.click_count, window, cx);
        true
    }

    /// The pointer moved; returns whether the board took it (dragging its divider, a press held on it, or over it).
    pub(super) fn metro_board_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) -> bool {
        let p = V2::from_point(e.position);
        let left = e.pressed_button == Some(MouseButton::Left);
        let on_divider = self.views.metro.board.on_divider(p);
        let b = &mut self.views.metro.board;
        if let Some((x0, w0)) = b.resize {
            if left {
                b.live = Some(w0 - (p.x - x0));
                cx.notify();
            } else {
                self.metro_board_resized(cx);
            }
            return true;
        }
        if b.pressed {
            b.pressed = left;
            self.mouse_move(p, left, e.modifiers, cx);
            return true;
        }
        if over && (b.rect.is_some_and(|r| r.contains(p)) || on_divider) {
            if self.views.metro.hover.take_hovered().is_some() {
                cx.notify();
            }
            self.mouse_move(p, false, e.modifiers, cx);
            cx.notify(); // the divider's cursor
            return true;
        }
        if self.core.pointer_mut().hovered.take().is_some() {
            cx.notify();
        }
        false
    }

    /// The left button went up; returns whether the board had it.
    pub(super) fn metro_board_up(&mut self, p: V2, cx: &mut Context<Self>) -> bool {
        if self.views.metro.board.resize.is_some() {
            self.metro_board_resized(cx);
            return true;
        }
        if std::mem::take(&mut self.views.metro.board.pressed) {
            self.mouse_up(p, cx);
            return true;
        }
        false
    }

    /// The divider was let go: the board's width as shown goes into the settings.
    fn metro_board_resized(&mut self, cx: &mut Context<Self>) {
        let b = &mut self.views.metro.board;
        b.resize = None;
        let Some(width) = b.live.take().and(b.rect.map(|r| r.width())) else { return };
        Shared::change_settings_if(cx, |s| {
            let changed = (s.metro_board_width - width).abs() > 0.5;
            if changed {
                s.metro_board_width = width;
            }
            changed
        });
        cx.notify();
    }

    /// The wheel over the board scrolls its rows; returns whether it was over the board.
    pub(super) fn metro_board_wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) -> bool {
        let p = V2::from_point(e.position);
        if !self.views.metro.board.rect.is_some_and(|r| r.contains(p)) {
            return false;
        }
        if e.modifiers.control || e.modifiers.platform {
            return true;
        }
        let notch = self.core.viewport().layout().notch(Shared::get(cx).settings().scroll_lines);
        let d = e.delta.pixel_delta(gpui::px(notch / LINES_PER_NOTCH));
        let lines = match e.delta {
            gpui::ScrollDelta::Lines(l) => l.y / LINES_PER_NOTCH,
            gpui::ScrollDelta::Pixels(_) => 0.0,
        };
        self.wheel(v2(f32::from(d.x), f32::from(d.y)), lines, e.modifiers, cx);
        true
    }

    /// Where the rename field of row `row` goes: over its name on the board (`None` without the board).
    pub(in crate::list) fn metro_rename_rect(&self, row: usize) -> Option<Rect> {
        self.views.metro.board.rect?;
        let item = self.core.viewport().layout().item_rect(row).translate(self.core.viewport().origin());
        let (x, w) = self.views.classic.header.cols.iter().find(|c| c.0 == Column::Name).map(|c| (c.1, c.2))?;
        let left = item.left() + x + m::CELL_PAD + m::ICON_SMALL + m::ICON_GAP - 4.0;
        let (h, cy) = (m::LIST_ROW_HEIGHT - 4.0, item.center().y);
        Some(Rect::from_min_max(v2(left, cy - h / 2.0), v2(item.left() + x + w - 4.0, cy + h / 2.0)))
    }
}
