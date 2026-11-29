//! One paint of the file list on a GPUI canvas: geometry for the current view, scrolling, the visible items, the
//! rubber band, the sticky column header (details), scroll bars and the empty-folder message; and the window-level
//! mouse listeners that feed [`super::pointer`]. Only visible items are touched, so a 100k folder paints like a
//! small one.

use super::geom::{Rect, V2, v2};
use super::layout::Layout;
use super::paint::IconCtx;
use super::text::Painter;
use super::{FileList, columns, details, grid};
use crate::icons::Icons;
use crate::shared::Shared;
use crate::theme::metrics as m;
use filemar_core::settings::ViewMode;
use gpui::{
    BorrowAppContext as _, Bounds, Context, CursorStyle, DispatchPhase, Entity, Hitbox, HitboxBehavior, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta, ScrollWheelEvent, Styled as _,
    Window, canvas,
};

/// GPUI reports a wheel notch as 3 lines (Linux: its `SCROLL_LINES`; Windows: the system's "lines per notch",
/// 3 by default); filemar's own setting (rows per notch) replaces that.
const GPUI_LINES_PER_NOTCH: f32 = 3.0;

/// Where the content is on screen in this paint.
#[derive(Clone)]
pub(super) struct Frame {
    pub(crate) layout: Layout,
    /// Window position of the content origin.
    pub(crate) origin: V2,
    /// Visible part of the content, in content coordinates.
    pub(crate) viewport: Rect,
    /// Visible part on screen, without the sticky header.
    pub(crate) clip: Rect,
}

impl Frame {
    pub(super) fn screen_rect(&self, r: Rect) -> Rect {
        r.translate(self.origin)
    }
}

/// Cell size of the icon views for an icon of `icon` points.
pub(super) fn icon_cell(icon: f32) -> V2 {
    v2(icon + m::ICON_CELL_EXTRA_WIDTH, icon + m::ICON_CELL_TEXT_HEIGHT)
}

/// The canvas element painting `list`.
pub(super) fn element(list: Entity<FileList>) -> impl IntoElement {
    canvas(
        move |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| list.update(cx, |l, cx| l.paint(bounds, hitbox, window, cx)),
    )
    .size_full()
}

impl FileList {
    fn paint(&mut self, bounds: Bounds<Pixels>, hitbox: Hitbox, window: &mut Window, cx: &mut Context<Self>) {
        self.browsing.mark_shown();
        self.reload_if_stale(cx);
        self.sync_cut(cx);
        let network = Shared::get(cx).network().snapshot();
        self.annotations.places_mut().sync_unreachable(&self.core, &network);
        // The view changed to or from details: group or ungroup it.
        if self.grouping.outdated(self.core.mode()) {
            self.rebuild_view();
        }
        self.leave_views(window, cx);
        self.paint_view(bounds, hitbox, window, cx);
    }

    /// Paints the classic views: details, list, tiles and icons.
    pub(super) fn paint_classic(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = &Shared::get(cx).settings();
        let (icon, thumbnails_on, stripes, sort_key) =
            (self.icon_size(), s.show_thumbnails, s.alternating_rows, self.core.shown().sort().key);
        let area = Rect::from_bounds(bounds);
        let layout = match self.core.mode() {
            ViewMode::Details => {
                let shown = columns::Shown {
                    cloud: self.annotations.places_mut().is_cloud(self.core.folder()),
                    search: self.search_scope(),
                    trash: self.in_trash(),
                    tagged: self.in_tag_view() || self.in_compare_view(),
                    checksums: self.has_checksums(),
                    compare: self.is_comparing(),
                };
                let avail = area.width() - 2.0 * m::LIST_MARGIN - super::scroll::BAR;
                if self.auto_widths_stale() {
                    Icons::ensure(cx);
                    cx.update_global::<Icons, _>(|icons, cx| {
                        let mut painter = Painter::new(window, cx);
                        self.measure_auto_widths(&mut painter, icons);
                    });
                }
                columns::arrange(&mut self.views.classic.header, &self.look.columns, &self.look.widths, shown, avail);
                Icons::ensure(cx);
                let (stamp, exts) = (self.core.content().index_stamp(), self.core.listing().extensions().len());
                if self.grouping.types_stale(stamp, exts, cx.global::<Icons>().names_received()) {
                    let listing = self.core.listing();
                    let again =
                        cx.update_global::<Icons, _>(|icons, _| self.grouping.sync_types(listing, stamp, icons));
                    if again {
                        self.rebuild_view();
                    }
                }
                Layout::details(self.views.classic.header.total_width(), icon, self.grouping.rows())
            }
            ViewMode::List => Layout::list(area.size(), icon),
            ViewMode::Tiles => Layout::tiles(area.size(), icon),
            ViewMode::MediumIcons
            | ViewMode::LargeIcons
            | ViewMode::Landscape
            | ViewMode::Timeline
            | ViewMode::Fsn
            | ViewMode::Metro
            | ViewMode::Fps
            | ViewMode::Platformer
            | ViewMode::Icicle
            | ViewMode::Treemap
            | ViewMode::Sunburst
            | ViewMode::Calendar
            | ViewMode::Library => Layout::grid(icon_cell(icon), area.size()),
        };
        self.core.viewport_mut().set_layout(layout.clone());
        let details_view = self.core.mode() == ViewMode::Details;
        let top = if details_view { m::LIST_HEADER_HEIGHT } else { 0.0 };
        let before = self.core.viewport().scroll().offset;
        let rows = self.core.shown().view().len();
        self.core.viewport_mut().scroll_mut().update(layout.content_size(rows, area.size()), area.size());
        if let Some(item) = self.core.viewport_mut().scroll_mut().to_item.take()
            && let Some(row) = filemar_fs::listing::row_of(self.core.shown().view(), item)
        {
            self.core.viewport_mut().scroll_mut().show(layout.item_rect(row), top);
        }
        if self.core.viewport().scroll().offset != before && self.rename.is_open() {
            cx.notify(); // the rename field follows
        }
        let origin = area.min - self.core.viewport().scroll().offset;
        self.core.viewport_mut().set_origin(origin);
        self.rename.drop_if_lost(self.core.shown().view());
        self.core.viewport_mut().set_body(Rect::from_min_max(v2(area.left(), area.top() + top), area.max));
        let over = hitbox.is_hovered(window);
        let pointer = V2::from_point(window.mouse_position());
        self.core.pointer_mut().pos = pointer;
        if self.core.pointer().band.is_none() && !self.views.classic.header.is_busy() {
            let vp = self.core.viewport();
            let hovered =
                if over { vp.layout().hit(pointer - vp.origin(), self.core.shown().view().len()) } else { None };
            self.core.pointer_mut().hovered = hovered;
            if self.core.viewport().scroll().on_bar(pointer) || !self.core.viewport().body().contains(pointer) {
                self.core.pointer_mut().hovered = None;
            }
        }
        let frame = Frame {
            layout,
            origin: self.core.viewport().origin(),
            viewport: Rect::from_min_size(self.core.viewport().scroll().offset, area.size()),
            clip: self.core.viewport().body(),
        };
        let old_tip = self.core.pointer().tip.map(|t| t.1);
        self.core.pointer_mut().tip = None;
        let scale = window.scale_factor();
        let this = cx.entity().downgrade();
        Icons::ensure(cx);
        cx.update_global::<Icons, _>(|icons, cx| {
            self.core.content_mut().icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut painter = Painter::new(window, cx);
            let thumbnails = thumbnails_on
                && (!matches!(self.core.mode(), ViewMode::Details | ViewMode::List) || icon >= details::THUMBNAIL_MIN);
            let mut ic = IconCtx { icons, scale, thumbnails, palette: self.core.palette() };
            painter.clipped(area, |pt| {
                pt.clipped(frame.clip, |pt| match self.core.mode() {
                    ViewMode::Details => {
                        details::paint(self, pt, &frame, &mut ic, icon, stripes);
                        let (palette, width) = (ic.palette, self.views.classic.header.total_width());
                        let icons = &mut *ic.icons;
                        let list = &*self;
                        list.grouping.paint_heads(pt, &frame, width, palette, |label, text| {
                            list.group_label(label, icons, text)
                        });
                    }
                    _ => grid::paint(self, pt, &frame, &mut ic, icon),
                });
                self.paint_band(pt, &frame);
                if details_view {
                    let bar = Rect::from_min_max(area.min, v2(area.right(), area.top() + m::LIST_HEADER_HEIGHT));
                    columns::paint(self, pt, bar, self.core.viewport().origin().x + m::LIST_MARGIN, pointer, sort_key);
                }
                self.empty_message(pt, frame.clip);
                let (body, palette) = (self.core.viewport().body(), self.core.palette());
                self.core.viewport_mut().scroll_mut().paint(pt, body, pointer, palette);
            });
            if ic.icons.take_missed() {
                ic.icons.wait(this.entity_id());
            }
        });
        if self.core.pointer().tip.map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if self.views.classic.header.on_grip(pointer) {
            window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
        }
        if self.band_autoscroll() {
            crate::anim::request_frame(window, cx);
        }
        listen(this, hitbox, window);
    }

    pub(super) fn paint_band(&self, painter: &mut Painter, frame: &Frame) {
        let Some(band) = &self.core.pointer().band else { return };
        let rect = frame.screen_rect(band.rect());
        if rect.width() < 1.0 && rect.height() < 1.0 {
            return;
        }
        let p = self.core.palette();
        painter.clipped(frame.clip, |pt| {
            pt.rect(rect, 0.0, super::text::faded(p.accent, 0.15));
            pt.stroke(rect, 0.0, 1.0, p.accent);
        });
    }

    pub(super) fn empty_message(&self, painter: &mut Painter, clip: Rect) {
        self.info().empty_message(&self.core, painter, clip);
    }
}

/// The window-level mouse listeners of this paint: presses over the list, and moves and releases while the list
/// has the pointer (dragging), so a band or a column drag goes on outside the list.
fn listen(this: gpui::WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let p = V2::from_point(e.position);
        let _ = list.update(cx, |l, cx| l.mouse_down(e.button, p, e.modifiers, e.click_count, window, cx));
        if e.button == MouseButton::Left {
            window.capture_pointer(hb.id);
        }
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let over = hb.is_hovered(window);
        let p = V2::from_point(e.position);
        let left = e.pressed_button == Some(MouseButton::Left);
        let _ = list.update(cx, |l, cx| {
            if over || left {
                l.mouse_move(p, left, e.modifiers, cx);
            } else {
                l.mouse_exit(cx);
            }
        });
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
            return;
        }
        let _ = hb.is_hovered(window);
        let p = V2::from_point(e.position);
        let _ = list.update(cx, |l, cx| l.mouse_up(p, cx));
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        // Wheel notches (zoom counts them too); touchpads report pixels.
        let notches = match e.delta {
            ScrollDelta::Lines(l) => l.y / GPUI_LINES_PER_NOTCH,
            ScrollDelta::Pixels(p) => f32::from(p.y) / 50.0,
        };
        let _ = this.update(cx, |l, cx| {
            // A notch moves the rows set in the settings; touchpads keep their own pixel distance.
            let notch = l.core.viewport().layout().notch(Shared::get(cx).settings().scroll_lines);
            let d = e.delta.pixel_delta(gpui::px(notch / GPUI_LINES_PER_NOTCH));
            l.wheel(v2(f32::from(d.x), f32::from(d.y)), notches, e.modifiers, cx);
        });
        cx.stop_propagation();
    });
}
