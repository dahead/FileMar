//! The picture view behind [`ListView`](filemar_view::view_roles::ListView). Its mouse and its keys are the list's own
//! rows on the tiles' geometry. Its own are the zoom, which steps through the view's tile widths and keeps the chosen
//! one in the view's section of the settings, the commands that choose the tiles' shape, the place of the rename
//! field on a tile and the answers of the worker that reads the pictures' sizes.

use super::{PREFS, PictureWall};
use crate::model::{PicturePrefs, TILE_SIZES, TileForm};
use crate::sizes::SizeMsg;
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_fs::listing::ItemIx;
use filemar_view::media_tiles::{self, TileWidth};
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use filemar_view::view_roles::{
    FrameInfo, ItemTargets, ListChange, RenameAt, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries,
    ViewRename,
};
use filemar_view::view_submenu::ViewSubmenu;
use gpui::{
    App, Bounds, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollEvent, Window,
};

impl ViewPaint for PictureWall {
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

impl ViewMouse for PictureWall {
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::Rows
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    /// Hover over the tiles, or a drag (the rubber band, the scroll bar) that goes on outside the list.
    fn mouse_move(&mut self, _: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let left = e.pressed_button == Some(MouseButton::Left);
        Some(if over || left { RowsMove::Move { left } } else { RowsMove::Exit })
    }

    fn mouse_up(&mut self, _: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        e.button == MouseButton::Left
    }

    fn wheel(&mut self, _: &mut ViewMut<'_>, _: &ScrollEvent, _: &mut App) -> bool {
        true
    }
}

impl ViewKeys for PictureWall {}

impl ViewDrop for PictureWall {}

impl PictureWall {
    /// The tile width after `change`: a step through the view's widths, or the width the view starts with;
    /// `None` where nothing changes.
    fn zoomed(&self, change: ZoomChange) -> Option<TileWidth> {
        TILE_SIZES.change(self.prefs.tile(), PicturePrefs::default().tile(), change)
    }

    /// Changes the view's section of the settings.
    fn change(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App, change: impl Fn(&mut PicturePrefs)) {
        vcx.host().change_views(cx, &mut |views| PREFS.change(views, &change));
        self.prefs = PREFS.get(vcx.host().view_sections(cx));
        vcx.notify();
    }
}

impl ViewCommands for PictureWall {
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, cx: &mut App) -> bool {
        if let Some(tile) = self.zoomed(change) {
            self.change(vcx, cx, |p| p.set_tile(tile));
        }
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, change: ZoomChange) -> Option<bool> {
        Some(self.zoomed(change).is_some())
    }

    /// The tile width against the width the view starts with.
    fn zoom_level(&self, _: &ViewRead<'_>) -> Option<ZoomLevel> {
        Some(ZoomLevel::of(self.prefs.tile().as_points(), PicturePrefs::default().tile().as_points()))
    }

    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, cx: &mut App) -> bool {
        let Some(PictureCmd::Tiles(form)) = PictureCmd::of(cmd) else { return false };
        self.change(vcx, cx, |p| p.form = form);
        true
    }

    fn command_state(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        PictureCmd::of(cmd).map(|_| true)
    }

    fn checked(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        let PictureCmd::Tiles(form) = PictureCmd::of(cmd)?;
        Some(self.prefs.form == form)
    }
}

/// The picture view's commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PictureCmd {
    /// The shape of the tiles.
    Tiles(TileForm),
}

filemar_view::view_commands!(PictureCmd in crate::ID {
    [Tiles(TileForm::Cropped)] = 0, "PictureTiles(Cropped)", filemar_i18n::tr_mark!("picture.cropped");
    [Tiles(TileForm::Whole)] = 1, "PictureTiles(Whole)", filemar_i18n::tr_mark!("picture.whole");
    [Tiles(TileForm::OwnShape)] = 2, "PictureTiles(OwnShape)", filemar_i18n::tr_mark!("picture.own_shape");
});

/// The picture view's commands in View menu order: the shapes of the tiles, in a submenu.
pub(super) const COMMANDS: &[ViewCmdSpec] =
    &[tiles(TileForm::Cropped), tiles(TileForm::Whole), tiles(TileForm::OwnShape)];

const fn tiles(form: TileForm) -> ViewCmdSpec {
    PictureCmd::Tiles(form).spec().submenu(ViewSubmenu::PictureTiles).check().context(&[ContextSlot::Look])
}

impl ViewLife for PictureWall {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = PREFS.get(vcx.host().view_sections(cx));
        vcx.notify();
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(msg) = msg.downcast::<SizeMsg>() {
            self.sizes.take(vcx, *msg);
        }
    }

    fn on_change(&mut self, _: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => self.sizes.forget(),
            ListChange::Applied(_) | ListChange::FoldersChanged(_) | ListChange::Hidden => {}
        }
    }

    fn leave(&mut self, _: &mut ViewMut<'_>, _: &mut Window) {
        self.sizes.forget();
    }
}

impl ViewQueries for PictureWall {}

impl ItemTargets for PictureWall {}

impl ViewRename for PictureWall {
    /// Along the lower edge of the item's tile, where the hovered tile shows its name.
    fn rename_at(&self, vcx: &ViewRead<'_>, item: ItemIx) -> RenameAt {
        media_tiles::rename_field(vcx, item)
    }
}
