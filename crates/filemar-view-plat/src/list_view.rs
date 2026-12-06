//! The platformer behind [`ListView`].

use super::act::Act;
use super::{Overlay, Plat};
use filemar_core::settings::ModeId;
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_ui_base::geom::V2;
use filemar_view::item_targets::{ItemOp, OpUse, Targets};
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts::{Finder, Source};
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange};
use filemar_view::view_roles::{
    ItemTargets, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::App;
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
        _: Hitbox,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.paint_frame(vcx, (b, f.now, f.more), w, cx);
    }
}

impl ViewKeys for Plat {
    /// Every key is the level's: the list's own keys stay off.
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, cx: &mut App) -> KeyUse {
        if self.key_pressed(vcx, e, cx) { KeyUse::Used } else { KeyUse::Unused }
    }

    fn key_up(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke, cx: &mut App) {
        self.player.key_released(ks, vcx.host().settings(cx));
    }
}

impl ViewDrop for Plat {
    /// The whole level takes drops into its folder.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, _: &[ItemPath], _: &mut App) -> DragOver {
        filemar_view::view_parts::drop_into_shown(vcx, p)
    }
}

impl ViewCommands for Plat {
    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, cx: &mut App) -> bool {
        let act = match cmd {
            MAP => Act::Open(Overlay::Map),
            OVERVIEW => Act::Open(Overlay::Overview),
            FIND => Act::Open(Overlay::List(Finder::new(Source::Items))),
            TRAVEL => Act::Open(Overlay::List(Finder::new(Source::Places))),
            BACKPACK => Act::Open(Overlay::Backpack),
            PICK_UP => Act::Take,
            c if c.is(DROP) => Act::Drop { moving: c.arg != 0 },
            EMPTY => Act::LetGo,
            // Throws the selected or carried files into the trash.
            THROW_AWAY => Act::Discard,
            _ => return false,
        };
        self.act(vcx, act, cx);
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        Some(match cmd {
            MAP | OVERVIEW | FIND | TRAVEL | BACKPACK => true,
            CLEANUP => true,
            // A selection or the item the character stands at.
            PICK_UP => {
                vcx.core.mode() == crate::MODE && (vcx.core.sel().count() > 0 || self.course.focus_item(vcx).is_some())
            }
            // The backpack is not empty.
            c if c.is(DROP) => self.pack.carries(vcx) && vcx.core.place_is(Place::takes_items),
            EMPTY => self.pack.carries(vcx),
            THROW_AWAY => self.pack.can_discard(vcx, self.course.focus_item(vcx).is_some()),
            _ => return None,
        })
    }
}

/// The platformer's commands.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[
    ViewCmdSpec::new(MAP, "PlatMap", filemar_i18n::tr_mark!("cmd.plat_map")),
    ViewCmdSpec::new(OVERVIEW, "PlatOverview", filemar_i18n::tr_mark!("cmd.plat_overview")),
    ViewCmdSpec::new(FIND, "PlatFind", filemar_i18n::tr_mark!("cmd.plat_find")),
    ViewCmdSpec::new(TRAVEL, "PlatTravel", filemar_i18n::tr_mark!("cmd.plat_travel")),
    ViewCmdSpec::new(BACKPACK, "PlatBackpack", filemar_i18n::tr_mark!("cmd.plat_backpack")),
    ViewCmdSpec::new(PICK_UP, "PlatPickUp", filemar_i18n::tr_mark!("cmd.plat_pick_up"))
        .on_items()
        .context(&[ContextSlot::Items]),
    ViewCmdSpec::new(DROP, "PlatDrop(false)", filemar_i18n::tr_mark!("cmd.plat_drop_copy"))
        .on_items()
        .context(&[ContextSlot::Paste]),
    ViewCmdSpec::new(DROP.with(1), "PlatDrop(true)", filemar_i18n::tr_mark!("cmd.plat_drop_move"))
        .on_items()
        .context(&[ContextSlot::Paste]),
    ViewCmdSpec::new(EMPTY, "PlatEmptyBackpack", filemar_i18n::tr_mark!("cmd.plat_empty_backpack"))
        .context(&[ContextSlot::Paste]),
    ViewCmdSpec::new(THROW_AWAY, "PlatThrowAway", filemar_i18n::tr_mark!("cmd.plat_throw_away"))
        .on_items()
        .context(&[ContextSlot::Paste]),
    ViewCmdSpec::new(CLEANUP, "PlatCleanup", filemar_i18n::tr_mark!("cmd.plat_cleanup"))
        .toggles(filemar_view::setting_toggle!(super::PREFS, cleanup))
        .on_items(),
];

const MAP: ViewCmd = ViewCmd::new("plat_map");
const OVERVIEW: ViewCmd = ViewCmd::new("plat_overview");
const FIND: ViewCmd = ViewCmd::new("plat_find");
const TRAVEL: ViewCmd = ViewCmd::new("plat_travel");
const BACKPACK: ViewCmd = ViewCmd::new("plat_backpack");
/// Cleaning up (run by the window, answered here).
const CLEANUP: ViewCmd = ViewCmd::new("plat_cleanup");
const PICK_UP: ViewCmd = ViewCmd::new("plat_pick_up");
/// Drops what is carried here (argument 1: moving it).
const DROP: ViewCmd = ViewCmd::new("plat_drop");
const EMPTY: ViewCmd = ViewCmd::new("plat_empty_backpack");
const THROW_AWAY: ViewCmd = ViewCmd::new("plat_throw_away");

impl ViewLife for Plat {
    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, cx: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => {
                if vcx.core.mode() == crate::MODE && !filemar_ui_base::anim::transitions_off(vcx.host().settings(cx)) {
                    let removed = stage!(self).removed_draws(&vcx.read(), applied);
                    self.watch.changes(&vcx.read(), applied, removed);
                }
            }
            ListChange::FoldersChanged(_) => {}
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

    fn receive(&mut self, vcx: &mut ViewMut<'_>, run: u64, msg: ViewMsg, cx: &mut App) {
        match msg.downcast::<super::PlatMsg>().map(|m| *m) {
            Ok(super::PlatMsg::Found(found)) => self.watch.set_found(vcx, run, *found),
            Ok(super::PlatMsg::Trash(checked)) => {
                match self.pack.trash_checked(vcx, *checked) {
                    Err(refusal) => self.screen.toast(vcx, refusal.to_string()),
                    Ok(thrown) => {
                        // Asked about first: the window's question says what happens.
                        if !thrown.asked {
                            self.screen.toast_undoable(vcx, &thrown, cx);
                        }
                        self.player.pose(false);
                    }
                }
                vcx.notify();
            }
            Err(_) => {}
        }
    }
}

impl ViewQueries for Plat {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<usize> {
        None
    }

    fn context_anchor(&self, _: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(stage!(self).player_screen().to_point())
    }
}

impl ViewRename for Plat {
    fn rename_rect(
        &self,
        _: &ViewRead<'_>,
        _: filemar_fs::listing::ItemIx,
    ) -> Option<Option<filemar_ui_base::geom::Rect>> {
        Some(Some(self.paint.field_rect(filemar_ui_base::theme::metrics::LIST_ROW_HEIGHT)))
    }
}

impl ItemTargets for Plat {
    /// The platformer only ever throws away into the trash, asking first for many files (also for a permanent
    /// delete).
    fn run_op(&mut self, vcx: &mut ViewMut<'_>, op: ItemOp, _: &Targets, cx: &mut App) -> OpUse {
        match op {
            ItemOp::Delete(_) => {
                self.act(vcx, Act::Discard, cx);
                OpUse::Handled
            }
        }
    }
}
