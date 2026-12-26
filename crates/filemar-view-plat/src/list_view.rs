//! The platformer behind [`ListView`].

use super::act::Act;
use super::{Overlay, Plat};
use crate::model::Direction;
use filemar_core::settings::ModeId;
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::path::Place;
use filemar_fs::path::{Item, ItemPath};
use filemar_fs::transfer::TransferMode;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::item_targets::{DeleteMode, ItemOp, OpUse, Targets};
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts::{DropView, Finder, Source};
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, RenameAt, TIP_SEPARATOR, TipId, ViewTip};
use filemar_view::view_roles::{
    ItemTargets, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::{App, SharedString};
use gpui::{Bounds, Hitbox, KeyDownEvent, Keystroke, Pixels, Point, Window};

impl ViewPaint for Plat {
    /// Follows the list and moves the character, so a door taken has led to its folder when the frame is painted.
    fn advance(&mut self, vcx: &mut ViewMut<'_>, b: Bounds<Pixels>, w: &mut Window, cx: &mut App) -> FrameInfo {
        let now = filemar_ui_base::anim::now();
        FrameInfo { now, more: self.advance_frame(vcx, (b, now), w, cx) }
    }

    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        f: FrameInfo,
        hitbox: Hitbox,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.paint_frame(vcx, (b, f.now, f.more), w, cx);
        // The item under the pointer, while nothing lies over the level and no door is passed.
        let free =
            hitbox.is_hovered(w) && matches!(self.screen.overlay, Overlay::None) && self.camera.transition.is_none();
        let pointer = V2::from_point(w.mouse_position());
        let hit = if free { stage!(self).item_hit(&vcx.read(), pointer) } else { None };
        let tip = hit.map(|hit| {
            let stage = stage!(self);
            let (min, max) = (hit.rect.min, hit.rect.max);
            (Rect::from_min_max(stage.screen_at(min.x, min.y), stage.screen_at(max.x, max.y)), hit.item)
        });
        self.hover.set(hit.map(|hit| hit.item), tip);
    }
}

impl ViewKeys for Plat {
    /// Every key is the level's: the list's own keys stay off.
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, cx: &mut App) -> KeyUse {
        if self.key_pressed(vcx, e, cx) { KeyUse::Used } else { KeyUse::Unused }
    }

    fn key_up(&mut self, _vcx: &mut ViewMut<'_>, ks: &Keystroke, _cx: &mut App) {
        self.player.key_released(ks, &self.prefs);
    }
}

impl ViewDrop for Plat {
    /// A folder's opening takes drops into it, the rest of the level into the shown one.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _: &mut App) -> DragOver {
        filemar_view::view_parts::track(self, vcx, p, dragged)
    }

    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.forget_drop()
    }
}

impl DropView for Plat {
    type Key = ItemIx;

    fn drop_key(&self) -> Option<ItemIx> {
        self.drop_folder
    }

    fn forget_drop(&mut self) -> bool {
        self.drop_folder.take().is_some()
    }

    /// The folder whose opening is under `p` takes the drop and is outlined;
    /// anywhere else the shown folder takes it. `None` refuses a folder dropped into itself or a folder below it.
    fn drop_target(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath]) -> Option<Place> {
        let folder = stage!(self).item_under(&vcx.read(), p).filter(|&i| vcx.core.listing().item(i).is_dir());
        let into_folder = folder.and_then(|i| Some((i, vcx.item_place(i)?)));
        let place = match &into_folder {
            Some((_, place)) => place.clone(),
            None => vcx.core.place()?.clone(),
        };
        if filemar_view::view_parts::into_itself(&place, dragged, vcx.host().path_case()) {
            return None;
        }
        self.drop_folder = into_folder.map(|(i, _)| i);
        Some(place)
    }
}

impl ViewCommands for Plat {
    /// Zoom changes the size of the level's pixels in whole steps of the screen's (out: more of the level at once).
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, _: &mut App) -> bool {
        if let Some(zoom) = self.camera.zoom.changed(change, self.paint.standard) {
            self.camera.zoom = zoom;
            vcx.notify();
        }
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, change: ZoomChange) -> Option<bool> {
        Some(self.camera.zoom.changed(change, self.paint.standard).is_some())
    }

    fn zoom_level(&self, _: &ViewRead<'_>) -> Option<ZoomLevel> {
        Some(self.camera.zoom.level(self.paint.standard))
    }

    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, cx: &mut App) -> bool {
        let Some(cmd) = PlatCmd::of(cmd) else { return false };
        let act = match cmd {
            PlatCmd::Map => Act::Open(Overlay::Map(Default::default())),
            PlatCmd::Overview => Act::Open(Overlay::Overview),
            PlatCmd::Find => Act::Open(Overlay::List(Finder::new(Source::Items))),
            PlatCmd::Travel => Act::Open(Overlay::List(Finder::new(Source::Places))),
            PlatCmd::Backpack => Act::Open(Overlay::Backpack),
            PlatCmd::Keys => Act::Open(Overlay::Keys),
            PlatCmd::PickUp => Act::Take,
            PlatCmd::Drop(mode) => Act::Drop(mode),
            PlatCmd::EmptyBackpack => Act::LetGo,
            // Throws the selected or carried files into the trash.
            PlatCmd::ThrowAway => Act::Discard,
            PlatCmd::Turn => Act::Turn,
            // A setting the window flips.
            PlatCmd::Cleanup => return false,
        };
        self.act(vcx, act, cx);
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        Some(match PlatCmd::of(cmd)? {
            PlatCmd::Map | PlatCmd::Overview | PlatCmd::Find | PlatCmd::Travel | PlatCmd::Backpack | PlatCmd::Keys => {
                true
            }
            PlatCmd::Cleanup | PlatCmd::Turn => true,
            // A selection or the item the character stands at.
            PlatCmd::PickUp => {
                vcx.core.mode() == crate::MODE && (vcx.core.sel().count() > 0 || self.course.focus_item(vcx).is_some())
            }
            // The backpack is not empty.
            PlatCmd::Drop(_) => self.pack.carries(vcx) && vcx.core.place_is(Place::takes_items),
            PlatCmd::EmptyBackpack => self.pack.carries(vcx),
            PlatCmd::ThrowAway => self.pack.can_discard(vcx, self.course.focus_item(vcx).is_some()),
        })
    }

    /// The command that turns the order around is checked while the items fill the storeys from the far end.
    fn checked(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        (PlatCmd::of(cmd) == Some(PlatCmd::Turn))
            .then(|| vcx.core.mode() == crate::MODE && self.course.arrangement.direction == Direction::TowardsGround)
    }
}

/// The platformer's commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlatCmd {
    Map,
    Overview,
    Find,
    Travel,
    Backpack,
    PickUp,
    /// Drops what is carried here.
    Drop(TransferMode),
    EmptyBackpack,
    ThrowAway,
    /// Cleaning up (a setting the window flips, answered here).
    Cleanup,
    /// Turns around which way the items fill the storeys.
    Turn,
    /// Every key of the view.
    Keys,
}

filemar_view::view_commands!(PlatCmd in crate::ID {
    [Map] = 0, "PlatMap", filemar_i18n::tr_mark!("cmd.plat_map");
    [Overview] = 1, "PlatOverview", filemar_i18n::tr_mark!("cmd.plat_overview");
    [Find] = 2, "PlatFind", filemar_i18n::tr_mark!("cmd.plat_find");
    [Travel] = 3, "PlatTravel", filemar_i18n::tr_mark!("cmd.plat_travel");
    [Backpack] = 4, "PlatBackpack", filemar_i18n::tr_mark!("cmd.plat_backpack");
    [PickUp] = 5, "PlatPickUp", filemar_i18n::tr_mark!("cmd.plat_pick_up");
    [Drop(TransferMode::Copy)] = 6, "PlatDrop(false)", filemar_i18n::tr_mark!("cmd.plat_drop_copy");
    [Drop(TransferMode::Move)] = 7, "PlatDrop(true)", filemar_i18n::tr_mark!("cmd.plat_drop_move");
    [EmptyBackpack] = 8, "PlatEmptyBackpack", filemar_i18n::tr_mark!("cmd.plat_empty_backpack");
    [ThrowAway] = 9, "PlatThrowAway", filemar_i18n::tr_mark!("cmd.plat_throw_away");
    [Cleanup] = 10, "PlatCleanup", filemar_i18n::tr_mark!("cmd.plat_cleanup");
    [Keys] = 12, "PlatKeys", filemar_i18n::tr_mark!("cmd.plat_keys");
    [Turn] = 13, "PlatTurn", filemar_i18n::tr_mark!("cmd.plat_turn");
});

/// The platformer's commands in View menu order.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[
    PlatCmd::Map.spec(),
    PlatCmd::Overview.spec(),
    PlatCmd::Find.spec(),
    PlatCmd::Travel.spec(),
    PlatCmd::Backpack.spec(),
    PlatCmd::Keys.spec(),
    PlatCmd::PickUp.spec().on_items().context(&[ContextSlot::Items]),
    PlatCmd::Drop(TransferMode::Copy).spec().on_items().context(&[ContextSlot::Paste]),
    PlatCmd::Drop(TransferMode::Move).spec().on_items().context(&[ContextSlot::Paste]),
    PlatCmd::EmptyBackpack.spec().context(&[ContextSlot::Paste]),
    PlatCmd::ThrowAway.spec().on_items().context(&[ContextSlot::Paste]),
    PlatCmd::Cleanup.spec().toggles(filemar_view::setting_toggle!(super::PREFS, cleanup)).on_items(),
    PlatCmd::Turn.spec().check(),
];

impl ViewLife for Plat {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = crate::prefs::Prefs::read(vcx, cx);
        vcx.notify();
    }

    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => {
                if vcx.core.mode() == crate::MODE && !self.prefs.motion.transitions_off() {
                    let removed = stage!(self).removed_draws(&vcx.read(), applied);
                    self.watch.changes(&vcx.read(), applied, removed);
                }
            }
            ListChange::FoldersChanged(_) | ListChange::Hidden => {}
        }
    }

    fn enter(&mut self, vcx: &mut ViewMut<'_>, from: ModeId) {
        self.back_to = Some(from);
        self.course.built = None;
        self.course.folder = None;
        self.screen.overlay = Overlay::None;
        self.player.release_keys();
        self.course.start_at = vcx.core.sel().cursor().map(|c| vcx.core.content().item_ref(c));
    }

    /// Drops the frame image and the held keys; the folder scan keeps running.
    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.paint.release(window);
        self.player.release_keys();
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, cx: &mut App) {
        match msg.downcast::<super::PlatMsg>().map(|m| *m) {
            Ok(super::PlatMsg::Found { load, found }) => self.watch.set_found(vcx, load, *found),
            Ok(super::PlatMsg::Trash(checked)) => {
                match self.pack.trash_checked(vcx, *checked) {
                    Err(refusal) => self.screen.toast(vcx, refusal.to_string()),
                    Ok(thrown) => {
                        // Asked about first: the window's question says what happens.
                        if !thrown.asked {
                            self.screen.toast_undoable(vcx, &thrown, cx);
                        }
                        self.player.pose(super::player::PoseKind::Interact);
                    }
                }
                vcx.notify();
            }
            Err(_) => {}
        }
    }
}

impl ViewQueries for Plat {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<Row> {
        None
    }

    fn context_anchor(&self, _: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(stage!(self).player_screen().to_point())
    }

    /// The filter's matches among the shown items: the level keeps every item and marks them itself.
    fn filter_matches(&self, vcx: &ViewRead<'_>) -> Option<usize> {
        self.finds.count(vcx)
    }

    /// The item under the pointer: its name, type, size or entry count, and date. None once the level was built
    /// for other items than the list shows now (the item's index belongs to the old ones).
    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let current = vcx.core.mode() == crate::MODE && self.course.level_items(vcx).is_some();
        let (rect, item) = self.hover.tip().filter(|_| current)?;
        let text = format!("{}{TIP_SEPARATOR}{}", vcx.display_name(item), stage!(self).detail(vcx, item));
        Some(ViewTip { rect, id: TipId::new(crate::ID, u64::from(item.as_u32())), text: SharedString::from(text) })
    }

    /// The whole scene.
    fn chosen_rects(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        vec![vcx.core.viewport().body()]
    }
}

impl ViewRename for Plat {
    fn rename_at(&self, _: &ViewRead<'_>, _: filemar_fs::listing::ItemIx) -> RenameAt {
        RenameAt::At(self.paint.field_rect(filemar_ui_base::theme::metrics::LIST_ROW_HEIGHT))
    }
}

impl ItemTargets for Plat {
    /// With nothing selected, the window's item commands act on the highlighted target: the file the character
    /// stands at (all files of its stack), or the folder.
    fn picks(&self) -> bool {
        self.course.at.is_some()
    }

    fn picked(&self, vcx: &ViewRead<'_>) -> Vec<Item> {
        let Some(item) = self.course.focus_item(vcx) else { return Vec::new() };
        let members = self.exhibits.members(vcx, item);
        let item_of = |i| Some(Item::new(vcx.item_location(i)?.to_path_buf(), vcx.core.listing().item(i).kind()));
        members.into_iter().filter_map(item_of).collect()
    }

    /// Delete throws away the platformer's way (the backpack's files, else the selection or the highlighted target,
    /// asking first for many files); Shift+Delete leaves the permanent delete, with its question, to the window.
    fn run_op(&mut self, vcx: &mut ViewMut<'_>, op: ItemOp, _: &Targets, cx: &mut App) -> OpUse {
        match op {
            ItemOp::Delete(DeleteMode::Trash) => {
                self.act(vcx, Act::Discard, cx);
                OpUse::Handled
            }
            ItemOp::Delete(DeleteMode::Permanent) => OpUse::Unhandled,
        }
    }
}
