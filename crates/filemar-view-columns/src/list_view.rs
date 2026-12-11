//! The column view behind [`ListView`](filemar_view::view_roles::ListView): it paints the strip of columns, the
//! active one with the list's own rows. Its zoom steps through the details view's icon sizes and keeps the chosen
//! one in the view's section of the tab's look; the keys are the list's.

use super::{Columns, LOOK};
use crate::active::Pointer;
use crate::model::{ColumnWidth, IconSize};
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_fs::listing::ItemIx;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_view::paint::IconCtx;
use filemar_view::rows::THUMBNAIL_MIN;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use filemar_view::view_host::with_icons;
use filemar_view::view_roles::{
    FrameInfo, ItemTargets, RenameAt, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::{App, Bounds, Hitbox, Pixels, Window};

impl Columns {
    /// The size of the rows' icons, from the tab's look.
    fn icon_size(vcx: &ViewRead<'_>) -> IconSize {
        LOOK.get(vcx.status().look).icon()
    }
}

impl ViewPaint for Columns {
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        _: FrameInfo,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        self.area = area;
        let icon = Self::icon_size(&vcx.read()).as_points();
        let thumbnails = vcx.host().prefs(cx).thumbnails.shown() && icon >= THUMBNAIL_MIN;
        let width = ColumnWidth::default().as_points().min(area.width());
        let column = Rect::from_min_size(area.min, v2(width, area.height()));
        let pointer = Pointer { at: V2::from_point(window.mouse_position()), over: hitbox.is_hovered(window) };
        vcx.core.pointer_mut().pos = pointer.at;
        let old_tip = vcx.core.pointer().tip.map(|t| t.1);
        vcx.core.pointer_mut().tip = None;
        let (scale, list, palette) = (window.scale_factor(), vcx.core.list_id(), vcx.core.palette());
        with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            let mut ic = IconCtx { icons, scale, thumbnails, palette };
            pt.clipped(area, |pt| {
                pt.rect(area, 0.0, palette.content);
                self.active.paint(vcx, pt, &mut ic, column, icon, pointer);
            });
            if ic.icons.take_missed() {
                ic.icons.wait(list);
            }
        });
        if vcx.core.pointer().tip.map(|t| t.1) != old_tip {
            vcx.notify(); // the tooltip target moved (render places it)
        }
        if self.active.pressed() && vcx.core.band_autoscroll() {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl ViewKeys for Columns {}

impl ViewDrop for Columns {}

impl ViewCommands for Columns {
    /// A step through the details view's icon sizes, or back to the size the view starts with.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, _: &mut App) -> bool {
        if let Some(icon) = Self::icon_size(&vcx.read()).changed(change) {
            vcx.request(ListRequest::EditLook(Box::new(move |s| _ = LOOK.change(s, |l| l.set_icon(icon)))));
            let cursor = vcx.core.sel().cursor();
            vcx.core.viewport_mut().scroll_mut().to_item = cursor;
            vcx.notify();
        }
        true
    }

    fn can_zoom(&self, vcx: &ViewRead<'_>, change: ZoomChange) -> Option<bool> {
        Some(Self::icon_size(vcx).changed(change).is_some())
    }

    /// The icon size against the size the view starts with.
    fn zoom_level(&self, vcx: &ViewRead<'_>) -> Option<ZoomLevel> {
        Some(ZoomLevel::of(Self::icon_size(vcx).as_points(), IconSize::STANDARD.as_points()))
    }
}

impl ViewLife for Columns {}

impl ViewQueries for Columns {
    /// The top left corner of the strip.
    fn origin(&self, _: &ViewRead<'_>) -> V2 {
        self.area.min
    }
}

impl ItemTargets for Columns {}

impl ViewRename for Columns {
    /// Over the item's name in the active column.
    fn rename_at(&self, vcx: &ViewRead<'_>, item: ItemIx) -> RenameAt {
        RenameAt::in_view(self.active.rename_rect(vcx, item))
    }
}
