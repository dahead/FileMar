//! The first-person view behind `ListView` (frames are `paint`'s, keys `keys`', the mouse `input`'s).

use super::{Fps, Overlay};
use filemar_core::settings::ModeId;
use filemar_fs::listing::Row;
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_fs::transfer::TransferMode;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts::{self, Finder, Source};
use filemar_view::view_roles::{DragOver, ListChange, RenameAt};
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
        let Some(cmd) = FpsCmd::of(cmd) else { return false };
        let held = &mut self.steer.held;
        match cmd {
            FpsCmd::Automap => self.screen.open(vcx, Overlay::Automap, held, cx),
            FpsCmd::Inventory => self.screen.open(vcx, Overlay::Inventory, held, cx),
            FpsCmd::Find => self.screen.open(vcx, Overlay::List(Finder::new(Source::Items)), held, cx),
            FpsCmd::Teleport => self.screen.open(vcx, Overlay::List(Finder::new(Source::Places)), held, cx),
            FpsCmd::PickUp => {
                let aimed = self.level.aimed_item(&vcx.read(), self.arms.aim);
                self.pack.take_selection(vcx, aimed, &mut self.screen);
            }
            FpsCmd::Drop(mode) => self.pack.drop(vcx, mode, &mut self.screen),
            FpsCmd::EmptyInventory => self.pack.empty(vcx, &mut self.screen),
        }
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        let cmd = FpsCmd::of(cmd)?;
        let shown = vcx.core.mode() == crate::MODE;
        let carries = shown && !self.pack.inventory.is_empty();
        Some(match cmd {
            FpsCmd::Automap | FpsCmd::Find | FpsCmd::Teleport | FpsCmd::Inventory => true,
            // A selection or an aimed item.
            FpsCmd::PickUp => {
                shown && (vcx.core.sel().count() > 0 || self.level.aimed_item(vcx, self.arms.aim).is_some())
            }
            // The inventory is not empty.
            FpsCmd::Drop(_) => carries && vcx.core.place_is(Place::takes_items),
            FpsCmd::EmptyInventory => carries,
        })
    }
}

/// The first-person view's commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FpsCmd {
    Automap,
    Find,
    Teleport,
    Inventory,
    PickUp,
    /// Drops what is carried here.
    Drop(TransferMode),
    EmptyInventory,
}

filemar_view::view_commands!(FpsCmd in crate::ID {
    [Automap] = 0, "FpsAutomap", filemar_i18n::tr_mark!("cmd.fps_automap");
    [Find] = 1, "FpsFind", filemar_i18n::tr_mark!("cmd.fps_find");
    [Teleport] = 2, "FpsTeleport", filemar_i18n::tr_mark!("cmd.fps_teleport");
    [Inventory] = 3, "FpsInventory", filemar_i18n::tr_mark!("cmd.fps_inventory");
    [PickUp] = 4, "FpsPickUp", filemar_i18n::tr_mark!("cmd.fps_pick_up");
    [Drop(TransferMode::Copy)] = 5, "FpsDrop(false)", filemar_i18n::tr_mark!("cmd.fps_drop_copy");
    [Drop(TransferMode::Move)] = 6, "FpsDrop(true)", filemar_i18n::tr_mark!("cmd.fps_drop_move");
    [EmptyInventory] = 7, "FpsEmptyInventory", filemar_i18n::tr_mark!("cmd.fps_empty_inventory");
});

/// The first-person view's commands in View menu order.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[
    FpsCmd::Automap.spec(),
    FpsCmd::Find.spec(),
    FpsCmd::Teleport.spec(),
    FpsCmd::Inventory.spec(),
    FpsCmd::PickUp.spec().on_items().context(&[ContextSlot::Items]),
    FpsCmd::Drop(TransferMode::Copy).spec().on_items().context(&[ContextSlot::Paste]),
    FpsCmd::Drop(TransferMode::Move).spec().on_items().context(&[ContextSlot::Paste]),
    FpsCmd::EmptyInventory.spec().context(&[ContextSlot::Paste]),
];

impl ViewLife for Fps {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = crate::prefs::Prefs::read(vcx, cx);
        vcx.notify();
    }

    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => {
                self.watch.live.changes(vcx, applied, &self.level, &self.paint.sprites, self.prefs.motion)
            }
            ListChange::FoldersChanged(_) | ListChange::Hidden => {}
        }
    }

    /// The view was switched to from `from`: the room is built anew for the tab's folder.
    fn enter(&mut self, _: &mut ViewMut<'_>, from: ModeId) {
        self.back_to = Some(from);
        self.level.built = None;
        self.level.folder = None;
        self.screen.overlay = Overlay::None;
        self.steer.held.clear();
    }

    /// Lets the pointer go and drops the frame image; the counts scan keeps running.
    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.steer.look.unlock(window);
        self.paint.drop_image(window);
        self.steer.held.clear();
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(counted) = msg.downcast::<super::live::CountedFor>() {
            self.watch.counts.set(vcx, *counted);
        }
    }
}

impl ViewQueries for Fps {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<Row> {
        None
    }

    fn context_anchor(&self, _: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(self.paint.area.center().to_point())
    }

    /// The whole scene.
    fn chosen_rects(&self, _: &ViewRead<'_>) -> Vec<Rect> {
        vec![self.paint.area]
    }
}

impl ViewRename for Fps {
    fn rename_at(&self, _: &ViewRead<'_>, _: filemar_fs::listing::ItemIx) -> RenameAt {
        RenameAt::At(self.paint.field_rect(filemar_ui_base::theme::metrics::LIST_ROW_HEIGHT))
    }
}

impl ItemTargets for Fps {}
