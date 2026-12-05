//! The first-person view behind `ListView` (frames are `paint`'s, keys `keys`', the mouse `input`'s).

use super::{Fps, Overlay};
use filemar_core::settings::ModeId;
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_fs::transfer::TransferMode;
use filemar_ui_base::geom::V2;
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts::{self, Finder, Source};
use filemar_view::view_roles::{DragOver, ListChange};
use filemar_view::view_roles::{ItemTargets, ViewCommands, ViewDrop, ViewLife, ViewQueries, ViewRename};
use gpui::App;
use gpui::{Pixels, Point, Window};

impl ViewDrop for Fps {
    /// The whole room takes drops into its folder.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, _: &[ItemPath], _: &mut App) -> DragOver {
        view_parts::drop_into_shown(vcx, p)
    }
}

impl ViewCommands for Fps {
    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, cx: &mut App) -> bool {
        match cmd {
            AUTOMAP => self.screen.open(vcx, Overlay::Automap, &mut self.steer.held, cx),
            INVENTORY => self.screen.open(vcx, Overlay::Inventory, &mut self.steer.held, cx),
            FIND => self.screen.open(vcx, Overlay::List(Finder::new(Source::Items)), &mut self.steer.held, cx),
            TELEPORT => self.screen.open(vcx, Overlay::List(Finder::new(Source::Places)), &mut self.steer.held, cx),
            PICK_UP => {
                let aimed = self.level.aimed_item(&vcx.read(), self.arms.aim);
                self.pack.take_selection(vcx, aimed, &mut self.screen);
            }
            c if c.is(DROP) => self.pack.drop(vcx, c.transfer(), &mut self.screen),
            EMPTY => self.pack.empty(vcx, &mut self.screen),
            _ => return false,
        }
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        let shown = vcx.core.mode() == crate::MODE;
        let carries = shown && !self.pack.inventory.is_empty();
        Some(match cmd {
            AUTOMAP | FIND | TELEPORT | INVENTORY => true,
            // A selection or an aimed item.
            PICK_UP => shown && (vcx.core.sel().count() > 0 || self.level.aimed_item(vcx, self.arms.aim).is_some()),
            // The inventory is not empty.
            c if c.is(DROP) => carries && vcx.core.place_is(Place::takes_items),
            EMPTY => carries,
            _ => return None,
        })
    }
}

/// The first-person view's commands.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[
    ViewCmdSpec::new(AUTOMAP, "FpsAutomap", filemar_i18n::tr_mark!("cmd.fps_automap")),
    ViewCmdSpec::new(FIND, "FpsFind", filemar_i18n::tr_mark!("cmd.fps_find")),
    ViewCmdSpec::new(TELEPORT, "FpsTeleport", filemar_i18n::tr_mark!("cmd.fps_teleport")),
    ViewCmdSpec::new(INVENTORY, "FpsInventory", filemar_i18n::tr_mark!("cmd.fps_inventory")),
    ViewCmdSpec::new(PICK_UP, "FpsPickUp", filemar_i18n::tr_mark!("cmd.fps_pick_up"))
        .on_items()
        .context(&[ContextSlot::Items]),
    ViewCmdSpec::new(
        DROP.transferring(TransferMode::Copy),
        "FpsDrop(false)",
        filemar_i18n::tr_mark!("cmd.fps_drop_copy"),
    )
    .on_items()
    .context(&[ContextSlot::Paste]),
    ViewCmdSpec::new(
        DROP.transferring(TransferMode::Move),
        "FpsDrop(true)",
        filemar_i18n::tr_mark!("cmd.fps_drop_move"),
    )
    .on_items()
    .context(&[ContextSlot::Paste]),
    ViewCmdSpec::new(EMPTY, "FpsEmptyInventory", filemar_i18n::tr_mark!("cmd.fps_empty_inventory"))
        .context(&[ContextSlot::Paste]),
];

const AUTOMAP: ViewCmd = ViewCmd::new("fps_automap");
const INVENTORY: ViewCmd = ViewCmd::new("fps_inventory");
const FIND: ViewCmd = ViewCmd::new("fps_find");
const TELEPORT: ViewCmd = ViewCmd::new("fps_teleport");
const PICK_UP: ViewCmd = ViewCmd::new("fps_pick_up");
/// Drops what is carried here (argument 1: moving it).
const DROP: ViewCmd = ViewCmd::new("fps_drop");
const EMPTY: ViewCmd = ViewCmd::new("fps_empty_inventory");

impl ViewLife for Fps {
    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, cx: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => self.watch.live.changes(vcx, applied, cx, &self.level, &self.paint.sprites),
            ListChange::FoldersChanged(_) => {}
        }
    }

    /// The view was switched to from `from`: the room is built anew for the tab's folder.
    fn enter(&mut self, _: &mut ViewMut<'_>, from: ModeId) {
        self.back_to = Some(from);
        self.level.built = None;
        self.level.folder = None;
        self.screen.overlay = Overlay::None;
        self.steer.held = 0;
    }

    /// Lets the pointer go and drops the frame image; the counts scan keeps running.
    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.steer.look.unlock(window);
        self.paint.drop_image(window);
        self.steer.held = 0;
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, run: u64, msg: ViewMsg, _: &mut App) {
        if let Ok(counted) = msg.downcast::<super::live::Counted>() {
            let super::live::Counted { tree, names } = *counted;
            self.watch.counts.set(vcx, run, tree, names);
        }
    }
}

impl ViewQueries for Fps {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<usize> {
        None
    }

    fn context_anchor(&self, _: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(self.paint.area.center().to_point())
    }
}

impl ViewRename for Fps {
    fn rename_rect(
        &self,
        _: &ViewRead<'_>,
        _: filemar_fs::listing::ItemIx,
    ) -> Option<Option<filemar_ui_base::geom::Rect>> {
        Some(Some(self.paint.field_rect(filemar_ui_base::theme::metrics::LIST_ROW_HEIGHT)))
    }
}

impl ItemTargets for Fps {}
