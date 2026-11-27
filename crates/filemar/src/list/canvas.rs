//! One paint of the file list on a GPUI canvas: geometry for the current view, scrolling, the visible items, the
//! rubber band, the sticky column header (details), scroll bars and the empty-folder message; and the window-level
//! mouse listeners that feed [`super::pointer`]. Only visible items are touched, so a 100k folder paints like a
//! small one.

use super::geom::{Rect, V2, v2};
use super::layout::Layout;
use super::paint::IconCtx;
use super::text::{Align, Painter, Size};
use super::{FileList, columns, details, grid};
use crate::icons::Icons;
use crate::shared::Shared;
use crate::theme::metrics as m;
use filemar_core::i18n::t;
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
        self.shown_at = std::time::Instant::now();
        self.reload_if_stale(cx);
        self.sync_cut(cx);
        self.sync_unreachable(cx);
        self.sync_groups();
        if self.mode != ViewMode::Fps {
            self.fps_release(window);
        }
        if self.mode != ViewMode::Platformer {
            self.plat_release(window);
        }
        if !self.is_space() {
            self.space_leave();
        }
        if !self.is_calendar() {
            self.calendar_leave();
        }
        match self.mode {
            ViewMode::Fps => return self.paint_fps(bounds, hitbox, window, cx),
            ViewMode::Platformer => return self.paint_plat(bounds, hitbox, window, cx),
            ViewMode::Landscape | ViewMode::Fsn => return self.paint_landscape(bounds, hitbox, window, cx),
            ViewMode::Timeline => return self.paint_timeline(bounds, hitbox, window, cx),
            ViewMode::Metro => return self.paint_metro(bounds, hitbox, window, cx),
            ViewMode::Icicle | ViewMode::Treemap | ViewMode::Sunburst => {
                return self.paint_space(bounds, hitbox, window, cx);
            }
            ViewMode::Calendar => return self.paint_calendar(bounds, hitbox, window, cx),
            ViewMode::Library => return self.paint_library(bounds, hitbox, window, cx),
            _ => {}
        }
        let s = &Shared::get(cx).settings;
        let (icon, thumbnails_on, stripes, sort_key) =
            (self.icon_size(), s.show_thumbnails, s.alternating_rows, self.sort.key);
        let area = Rect::from_bounds(bounds);
        let layout = match self.mode {
            ViewMode::Details => {
                let shown = columns::Shown {
                    cloud: self.is_cloud(),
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
                columns::arrange(&mut self.header, &self.look.columns, &self.look.widths, shown, avail);
                Icons::ensure(cx);
                if self.type_groups_stale(cx.global::<Icons>()) {
                    cx.update_global::<Icons, _>(|icons, _| self.sync_type_groups(icons));
                }
                Layout::details(self.header.total_width(), icon, self.group_rows())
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
        self.layout = layout.clone();
        let details_view = self.mode == ViewMode::Details;
        let top = if details_view { m::LIST_HEADER_HEIGHT } else { 0.0 };
        let before = self.scroll.offset;
        self.scroll.update(layout.content_size(self.view.len(), area.size()), area.size());
        if let Some(item) = self.scroll.to_item.take()
            && let Some(row) = super::selection::row_of(&self.view, item)
        {
            self.scroll.show(layout.item_rect(row), top);
        }
        if self.scroll.offset != before && self.rename.is_some() {
            cx.notify(); // the rename field follows
        }
        self.origin = area.min - self.scroll.offset;
        self.drop_lost_rename();
        self.body = Rect::from_min_max(v2(area.left(), area.top() + top), area.max);
        let over = hitbox.is_hovered(window);
        let pointer = V2::from_point(window.mouse_position());
        self.pointer.pos = pointer;
        if self.pointer.band.is_none() && !self.header.is_busy() {
            self.pointer.hovered = if over { self.layout.hit(pointer - self.origin, self.view.len()) } else { None };
            if self.scroll.on_bar(pointer) || !self.body.contains(pointer) {
                self.pointer.hovered = None;
            }
        }
        let frame = Frame {
            layout,
            origin: self.origin,
            viewport: Rect::from_min_size(self.scroll.offset, area.size()),
            clip: self.body,
        };
        let old_tip = self.pointer.tip.map(|t| t.1);
        self.pointer.tip = None;
        let scale = window.scale_factor();
        let this = cx.entity().downgrade();
        Icons::ensure(cx);
        cx.update_global::<Icons, _>(|icons, cx| {
            if self.icon_generation.1 != self.load_generation {
                self.icon_generation = (icons.new_folder(self.icon_generation.0), self.load_generation);
            }
            icons.drop_evicted(window, cx);
            let mut painter = Painter::new(window, cx);
            let thumbnails = thumbnails_on
                && (!matches!(self.mode, ViewMode::Details | ViewMode::List) || icon >= details::THUMBNAIL_MIN);
            let mut ic = IconCtx { icons, scale, thumbnails, palette: self.palette };
            painter.clipped(area, |pt| {
                pt.clipped(frame.clip, |pt| match self.mode {
                    ViewMode::Details => {
                        details::paint(self, pt, &frame, &mut ic, icon, stripes);
                        let palette = ic.palette;
                        self.paint_group_heads(pt, &frame, ic.icons, palette);
                    }
                    _ => grid::paint(self, pt, &frame, &mut ic, icon),
                });
                self.paint_band(pt, &frame);
                if details_view {
                    let bar = Rect::from_min_max(area.min, v2(area.right(), area.top() + m::LIST_HEADER_HEIGHT));
                    columns::paint(self, pt, bar, self.origin.x + m::LIST_MARGIN, pointer, sort_key);
                }
                self.empty_message(pt, frame.clip);
                self.scroll.paint(pt, self.body, pointer, self.palette);
            });
            if ic.icons.take_missed() {
                ic.icons.wait(this.clone());
            }
        });
        if self.pointer.tip.map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if self.header.on_grip(pointer) {
            window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
        }
        if self.band_autoscroll() {
            crate::anim::request_frame(window, cx);
        }
        listen(this, hitbox, window);
    }

    pub(super) fn paint_band(&self, painter: &mut Painter, frame: &Frame) {
        let Some(band) = &self.pointer.band else { return };
        let rect = frame.screen_rect(band.rect());
        if rect.width() < 1.0 && rect.height() < 1.0 {
            return;
        }
        let p = self.palette;
        painter.clipped(frame.clip, |pt| {
            pt.rect(rect, 0.0, super::text::faded(p.accent, 0.15));
            pt.stroke(rect, 0.0, 1.0, p.accent);
        });
    }

    pub(super) fn empty_message(&self, painter: &mut Painter, clip: Rect) {
        // A running saved search counts as loading (the tab's spinner) but says "Searching" here.
        if !self.view.is_empty() || (self.is_loading() && !self.is_search_running()) {
            return;
        }
        let text = match &self.error {
            Some(e) => e.as_str(),
            None if self.is_search_running() => t("list.searching"),
            None if self.shown_saved_search().is_some() && !self.is_filtered() => t("saved_search.no_results"),
            None if self.search.is_some() => t("list.no_results_try_shorter"),
            None if self.is_filtered() => t("list.no_items_match_filter"),
            None if self.in_compare_view() => t("compare.no_duplicates_left"),
            None => t("common.folder_empty"),
        };
        let p = self.palette;
        let color = if self.error.is_some() { super::paint::ERROR } else { p.text_tertiary };
        let pos = v2(clip.center().x, clip.top() + 48.0 + painter.line_height(Size::Body) / 2.0);
        painter.text(pos, Align::Center, text, Size::Body, color);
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
            let notch = l.layout.notch(Shared::get(cx).settings.scroll_lines);
            let d = e.delta.pixel_delta(gpui::px(notch / GPUI_LINES_PER_NOTCH));
            l.wheel(v2(f32::from(d.x), f32::from(d.y)), notches, e.modifiers, cx);
        });
        cx.stop_propagation();
    });
}
