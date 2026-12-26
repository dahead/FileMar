//! The column view behind [`ListView`](filemar_view::view_roles::ListView). Its zoom steps through the details
//! view's icon sizes and keeps the chosen one in the view's section of the tab's look; it keeps the folder colors
//! of the settings, the rows a wheel notch scrolls and its own section of them, and takes its side columns'
//! readings' messages; folders filemar changed have their columns read again. A file drag over a side column
//! marks where it would land. The item picked in a side column is what the item commands act on.

use super::{Columns, LOOK};
use crate::active::name_field;
use crate::model::IconSize;
use crate::sides::ReadMsg;
use crate::theme as tc;
use filemar_core::settings::ModeId;
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_fs::listing::ItemIx;
use filemar_fs::path::{Item, ItemPath, Place};
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::item_targets::PickMenu;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts::into_itself;
use filemar_view::view_roles::{
    DragOver, FrameInfo, ItemTargets, KeyUse, ListChange, RenameAt, ViewCommands, ViewDrop, ViewKeys, ViewLife,
    ViewPaint, ViewQueries, ViewRename,
};
use gpui::{App, Bounds, Hitbox, KeyDownEvent, Pixels, Point, Window};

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
        self.paint_frame(vcx, bounds, hitbox, window, cx);
    }
}

impl ViewKeys for Columns {
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        self.key_pressed(vcx, &e.keystroke)
    }
}

impl ViewDrop for Columns {
    /// Over the active column the list's rows take the drop. Over a side column it goes to the folder under the
    /// pointer, else to the column's folder; a folder dropped onto itself or into a folder below it is refused.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _: &mut App) -> DragOver {
        let before = self.drop.take();
        let target = if self.active.holds(p) {
            if !vcx.core.place_is(Place::takes_items) {
                return DragOver { target: None, changed: before.is_some() };
            }
            vcx.grid_drop_target(p, dragged, |vcx, p| vcx.core.viewport().grid_hit(p, vcx.core.shown().view().len()))
        } else {
            self.side_drop(p).and_then(|(column, at, place)| {
                if into_itself(&place, dragged, vcx.host().path_case()) {
                    return None;
                }
                self.drop = Some((column, at));
                Some(place)
            })
        };
        DragOver { target, changed: self.drop != before }
    }

    /// The folders on the way to an archive take items, the archive does not.
    fn drops_beside(&self) -> bool {
        self.sides.folder().is_some()
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.drop.take().is_some()
    }
}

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

impl ViewLife for Columns {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        let prefs = vcx.host().prefs(cx);
        (self.colors, self.scroll_lines, self.motion) =
            (prefs.folder_colors.clone(), prefs.scroll_lines.get(), prefs.motion);
        self.marks = crate::model::ItemMarks::new(&prefs.favorites, &prefs.tags);
        self.tag_colors = prefs.tags.shown().map(|(_, tag)| tag.color.to_rgba()).collect();
        self.prefs = super::PREFS.get(vcx.host().view_sections(cx));
        self.sides.settings_changed();
        vcx.notify();
    }

    /// The view was switched to: the strip stands where it rests, without gliding there.
    fn enter(&mut self, _: &mut ViewMut<'_>, _: ModeId) {
        (self.slide, self.glide) = (None, None);
        self.sides.drop_pick();
    }

    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::FoldersChanged(folders) => {
                if self.sides.folders_changed(folders, vcx.host().path_case()) {
                    vcx.notify();
                }
            }
            ListChange::Leaving(_) | ListChange::Applied(_) | ListChange::Hidden => {}
        }
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(read) = msg.downcast::<ReadMsg>()
            && self.sides.receive(*read)
        {
            vcx.notify();
        }
    }
}

impl ViewQueries for Columns {
    /// The top left corner of the strip.
    fn origin(&self, _: &ViewRead<'_>) -> V2 {
        self.area.min
    }

    /// Below the start of the picked row while it is in view, else below the list's cursor.
    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        let Some((side, row)) = self.sides.picked() else { return vcx.core.cursor_anchor() };
        let at = side.row_rect(row).intersect(side.body.intersect(self.area));
        (at.height() > 0.0 && at.width() > 0.0).then(|| v2(at.left() + m::CELL_PAD, at.bottom()).to_point())
    }

    /// The picked row of a side column, else the list's selected rows.
    fn chosen_rects(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        match self.sides.picked() {
            Some((side, row)) => vec![side.row_rect(row).intersect(side.body.intersect(self.area))],
            None => vcx.core.selected_rects(),
        }
    }
}

/// The item picked in a side column, apart from the list's selection.
impl ItemTargets for Columns {
    fn picks(&self) -> bool {
        self.sides.picked().is_some()
    }

    fn picked(&self, _: &ViewRead<'_>) -> Vec<Item> {
        let item = self.sides.picked().and_then(|(side, row)| side.item(row));
        item.into_iter().map(|item| Item::new(item.place.to_path(), item.kind)).collect()
    }

    fn picked_in(&self, _: &ViewRead<'_>) -> Option<Place> {
        self.sides.picked().map(|(side, _)| side.folder.clone())
    }

    fn pick_menu(&self) -> PickMenu {
        PickMenu::Items
    }
}

impl ViewRename for Columns {
    /// Over the item's name in the active column.
    fn rename_at(&self, vcx: &ViewRead<'_>, item: ItemIx) -> RenameAt {
        RenameAt::in_view(self.active.rename_rect(vcx, item))
    }

    fn renames_pick(&self) -> bool {
        true
    }

    fn reveal_pick(&mut self, vcx: &mut ViewMut<'_>) {
        self.sides.reveal_pick();
        vcx.notify();
    }

    /// Over the name of the picked item in its side column.
    fn rename_pick_at(&self, vcx: &ViewRead<'_>) -> Option<Rect> {
        let (side, row) = self.sides.picked()?;
        let row = side.row_rect(row);
        let shown = side.body.intersect(self.area);
        let left = row.left() + m::CELL_PAD + Self::icon_size(vcx).as_points() + m::ICON_GAP;
        let right = row.right() - tc::ARROW_ROOM;
        shown.contains(v2(left, row.center().y)).then(|| name_field(left, right, row.center().y))
    }
}
