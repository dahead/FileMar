//! One paint of the file list on a GPUI canvas: the shown view's frame. The classic views are laid out here
//! (columns, geometry, scrolling, hover) and drawn by the rows component: the visible items, the rubber band,
//! the sticky column header (details), the scroll bar and the empty-folder message (the mouse reaches
//! [`filemar_view::pointer`] through the list's view mouse). Only visible items are touched, so a 100k folder paints
//! like a small one.

use super::annotations::SyncInputs;
use super::list_info::list_info;
use super::{Effects, FileList};
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::app_state::view_prefs::ViewPrefsStore;
use crate::icons::Icons;
use crate::list::view_states::ViewStates;
use crate::network::NetworkMonitor;
use crate::ops::clip::CutMark;
use filemar_core::settings::ClassicMode;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::metrics as m;
use filemar_view::columns::Needs;
use filemar_view::layout::Layout;
use filemar_view::paint::IconCtx;
use filemar_view::rows::{self, Frame, RowsCx, RowsStyle};
use filemar_view::scroll;
use filemar_view::view_cx::ViewMut;
use gpui::{BorrowAppContext as _, Bounds, Context, CursorStyle, Hitbox, Pixels, Window};

impl FileList {
    /// Paints the list's frame (called by the pane's canvas).
    pub(super) fn paint(
        &mut self,
        views: &mut ViewStates,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _span = filemar_ui_base::trace::span("list paint");
        self.prepare(cx);
        self.leave_views(views, window, cx);
        // A rename whose item is no longer shown ends.
        let mut rename = std::mem::take(&mut self.rename);
        rename.drop_if_lost(self.core.shown().view(), || match self.has_view_targets(views) {
            true => self.targets(views).items,
            false => Vec::new(),
        });
        self.rename = rename;
        self.paint_view(views, bounds, hitbox, window, cx);
        filemar_ui_base::trace::end(filemar_ui_base::trace::Stretch::TabSwitch);
        if !self.core.shown().view().is_empty() {
            filemar_ui_base::trace::end_n(
                filemar_ui_base::trace::Stretch::ShowFolder,
                Some(self.core.shown().view().len()),
            );
        }
    }

    /// Brings the parts up to date for the next frame: the only place a paint changes their state (the viewport, the
    /// pointer and the views' states in the core are the paint's own).
    fn prepare(&mut self, cx: &mut Context<Self>) {
        self.browsing.mark_shown();
        self.reload_if_stale(cx);
        let network = NetworkMonitor::get(cx).snapshot();
        let places = Discovery::get(cx).places_for(&network);
        let inputs = SyncInputs {
            core: &self.core,
            cut: cx.try_global::<CutMark>(),
            results: self.finding.results(),
            network: &network,
            prefs: ViewPrefsStore::read(cx),
            settings_version: SettingsStore::version(cx),
            places: &places,
            tag_order: self.uses_tag_order(),
        };
        // A folder was colored or the tag list changed (here, in the navigation pane, another window): followed here.
        let fx = self.annotations.sync(&inputs)
            // The view changed to or from one that shows groups: group or ungroup it.
            | self.grouping.follow_mode(self.core.mode())
            | self.sync_group_types(cx);
        self.reshape(fx);
    }

    /// Groups by type once the icon names came (only for the views that show groups).
    fn sync_group_types(&mut self, cx: &mut Context<Self>) -> Effects {
        if crate::app::views::registry().group_use(self.core.mode()) != filemar_view::registry::GroupUse::Shows {
            return Effects::NONE;
        }
        let (stamp, exts) = (self.core.content().index_stamp(), self.core.listing().extensions().len());
        if !self.grouping.types_stale(stamp, exts, cx.global::<Icons>().names_received()) {
            return Effects::NONE;
        }
        let listing = self.core.listing();
        cx.update_global::<Icons, _>(|icons, _| self.grouping.sync_types(listing, stamp, icons))
    }

    /// Paints the classic views: details, list, tiles and icons, with the rows component.
    pub(super) fn paint_classic(
        &mut self,
        views: &mut ViewStates,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prefs = ViewPrefsStore::read(cx);
        let (icon, stripes) = (self.icon_size(), prefs.stripes.on());
        // In the rows of small icons only a large enough zoom shows thumbnails.
        let thumbnails = match self.classic_mode() {
            ClassicMode::Details | ClassicMode::List => prefs.row_thumbnails(icon),
            ClassicMode::Tiles | ClassicMode::MediumIcons | ClassicMode::LargeIcons => prefs.thumbnails.shown(),
        };
        let area = Rect::from_bounds(bounds);
        let mode = self.classic_mode();
        let view = scroll::beside_bars(area, 0.0, self.core.palette());
        let layout = match mode {
            ClassicMode::Details => {
                let list = self.list_columns();
                let avail = area.width() - 2.0 * m::LIST_MARGIN - scroll::breadth(self.core.palette());
                if self.with_rows(views, |r| r.auto_widths_stale()) {
                    cx.update_global::<Icons, _>(|icons, cx| {
                        let mut painter = Painter::new(window, cx);
                        self.with_rows(views, |r| r.measure_auto_widths(&mut painter, icons));
                    });
                }
                let classic = filemar_core::folder_view::CLASSIC.get(&self.look.views);
                let registry = crate::app::columns::registry();
                rows::arrange(&mut views.classic.header, registry, &classic.columns, &classic.widths, list, avail);
                Layout::details(views.classic.header.total_width(), icon, self.grouping.starts())
            }
            ClassicMode::List => Layout::list(
                view.size() - v2(0.0, self.core.palette().look.sizes().scroll.reserved()),
                icon,
                self.grouping.starts(),
            ),
            ClassicMode::Tiles => Layout::tiles(view.size(), icon, self.grouping.starts()),
            ClassicMode::MediumIcons | ClassicMode::LargeIcons => {
                Layout::grid(rows::icon_cell(icon), view.size(), self.grouping.starts())
            }
        };
        self.core.viewport_mut().set_layout(layout.clone());
        let header = mode.shows_columns();
        let top = if header { m::LIST_HEADER_HEIGHT } else { 0.0 };
        let before = self.core.viewport().scroll().offset;
        let n = self.core.shown().view().len();
        let view = scroll::beside_bars(area, layout.content_size(n, view.size()).x, self.core.palette());
        self.core.viewport_mut().scroll_mut().update(layout.content_size(n, view.size()), view.size());
        if let Some(item) = self.core.viewport_mut().scroll_mut().to_item.take()
            && let Some(row) = filemar_fs::listing::row_of(self.core.shown().view(), item)
        {
            self.core.viewport_mut().scroll_mut().show(layout.reveal_rect(row), top);
        }
        if self.core.viewport().scroll().offset != before && self.rename.is_open() {
            cx.notify(); // the rename field follows
        }
        let origin = area.min - self.core.viewport().scroll().offset;
        self.core.viewport_mut().set_origin(origin);
        self.core.viewport_mut().set_body(Rect::from_min_max(v2(area.left(), area.top() + top), area.max));
        let over = hitbox.is_hovered(window);
        let pointer = V2::from_point(window.mouse_position());
        self.core.pointer_mut().pos = pointer;
        if self.core.pointer().band.is_none() && !views.classic.header.is_busy() {
            let hovered = if over { self.core.viewport().grid_hit(pointer, n) } else { None };
            self.core.pointer_mut().hovered = hovered;
            if self.core.viewport().scroll().on_bar(pointer) || !self.core.viewport().body().contains(pointer) {
                self.core.pointer_mut().hovered = None;
            }
            let group = if over { self.core.group_hit(pointer) } else { None };
            self.core.pointer_mut().group = group;
        }
        let frame = Frame {
            layout,
            origin: self.core.viewport().origin(),
            viewport: Rect::from_min_size(self.core.viewport().scroll().offset, area.size()),
            clip: self.core.viewport().body(),
            ground: self.core.palette().content,
        };
        let old_tip = self.core.pointer().tip.map(|t| t.1);
        self.core.pointer_mut().tip = None;
        let scale = window.scale_factor();
        let sheet = self.core.palette().look.list_sheet(self.core.palette()).filter(|_| header);
        let style = RowsStyle { icon, stripes, sheet };
        let page = self.page_frame(window, cx);
        let (shown_rows, part) = cx.update_global::<Icons, _>(|icons, cx| {
            self.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut painter = Painter::new(window, cx);
            let mut ic = IconCtx::new(icons, scale, thumbnails, &self.core, &painter);
            let shown = painter.clipped(area, |pt| {
                self.with_rows(views, |r| {
                    // The header and the scroll bar stay where they are while the page turns.
                    let shown = pt.paged(page, |pt| {
                        let shown_rows = pt.clipped(frame.clip, |pt| r.paint_items(pt, &frame, &mut ic, style));
                        r.paint_band(pt, &frame);
                        r.empty_message(pt, frame.clip);
                        shown_rows
                    });
                    if header {
                        let bar = Rect::from_min_max(area.min, v2(area.right(), area.top() + m::LIST_HEADER_HEIGHT));
                        r.paint_header(pt, bar, frame.origin.x + m::LIST_MARGIN, pointer);
                    }
                    r.paint_scroll_bar(pt, pointer, scroll::IdleBar::Shown);
                    shown
                })
            });
            filemar_view::paint::icons_painted(&mut self.core, &mut painter, &mut ic);
            shown
        });
        self.page.painted(part);
        // The media facts (dimensions, duration) of the rows the details view shows.
        if header && views.classic.header.cols.iter().any(|c| c.spec.needs.any(Needs::MEDIA)) {
            self.request_media(shown_rows);
        }
        if self.core.pointer().tip.map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if views.classic.header.on_grip(pointer) {
            window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
        }
        if self.core.band_autoscroll() {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl FileList {
    /// Marks the list as the unfocused half of the shown split view (its selection turns gray) or not.
    pub(crate) fn set_inactive(&mut self, inactive: bool, cx: &mut gpui::Context<Self>) {
        if self.core.viewport().inactive() != inactive {
            self.core.viewport_mut().set_inactive(inactive);
            cx.notify();
        }
    }
}

impl FileList {
    /// Makes a paint call into the rows component with the classic views' header and the list's groups. The rows
    /// only paint: they ask the list for nothing (no requests, events or repaints).
    pub(super) fn with_rows<R>(&mut self, views: &mut ViewStates, f: impl FnOnce(&mut RowsCx<'_, '_>) -> R) -> R {
        let info = list_info!(self);
        let mut vcx = ViewMut::quiet(&mut self.core, &info, self.host);
        let mut rcx =
            RowsCx { vcx: &mut vcx, facts: &info, header: &mut views.classic.header, groups: self.grouping.heads() };
        let result = f(&mut rcx);
        debug_assert!(vcx.is_quiet(), "the rows component asked the list for something");
        result
    }
}
