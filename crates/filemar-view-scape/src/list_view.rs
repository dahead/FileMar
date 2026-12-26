//! The landscape and FSN view behind [`ListView`]; when it is left, its scan keeps running and its scene stays, so
//! switching back shows it at once. Each role forwards to the part that does the work.

use super::fsn::can_prune;
use super::picked::drop_target;
use super::{Scape, ScapeMode, Sight, is_landscape};
use filemar_core::keys::{Key, KeyboardShortcut as Ks, Modifiers};
use filemar_core::step::Step;
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_fs::listing::Row;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cmd::{ContextSlot, SharedCmd, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, RenameAt};
use filemar_view::view_roles::{
    ItemTargets, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::App;
use gpui::{Bounds, Hitbox, KeyDownEvent, Keystroke, Pixels, Window};

impl ViewPaint for Scape {
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        b: Bounds<Pixels>,
        _: FrameInfo,
        h: Hitbox,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.paint_frame(vcx, b, h, w, cx);
    }
}

impl ViewKeys for Scape {
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    fn key_up(&mut self, _: &mut ViewMut<'_>, ks: &Keystroke, _: &mut App) {
        self.rig.keys.release(ks);
    }
}

impl ViewDrop for Scape {
    /// The platforms in the 3D scene take drops: the platform under the pointer, or the one the file under it
    /// stands on, else the shown folder; a folder dropped onto itself or into a folder below it is refused.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _: &mut App) -> DragOver {
        let before = self.drops.drop();
        if !vcx.core.viewport().body().contains(p) {
            return DragOver { target: None, changed: false };
        }
        vcx.core.viewport_mut().drag_scroll(p);
        self.drops.set_drop(None);
        // A scene older than the view would name another item.
        let current = self.paint.area.contains(p) && self.stage.is_current(self.key(&vcx.read()));
        let b = self.pick(p).filter(|_| current);
        let target = drop_target(vcx, Sight { stage: &self.stage, survey: &self.survey }, b, dragged);
        if let Some(platform) = target.platform {
            self.drops.set_drop(Some(platform));
            let hint = Sight { stage: &self.stage, survey: &self.survey }.drop_hint(&vcx.read(), platform);
            self.fx.live.note_drop(hint);
        }
        DragOver { target: target.place, changed: self.drops.drop() != before }
    }

    /// The drag left: no platform rises; returns whether one did.
    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.drops.take_drop()
    }
}

impl ViewCommands for Scape {
    /// The camera moves forward or back, or flies back to the overview of the shown folder.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, _: &mut App) -> bool {
        match change {
            ZoomChange::Step(ZoomStep::In) => self.rig.dolly(1.0),
            ZoomChange::Step(ZoomStep::Out) => self.rig.dolly(-1.0),
            ZoomChange::Reset => {
                let mode = ScapeMode::ruling(vcx.core.mode());
                self.rig.fly(mode.overview(&self.stage.scene, self.paint.area), self.prefs.motion);
            }
        }
        vcx.notify();
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, _: ZoomChange) -> Option<bool> {
        Some(true)
    }

    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, _: &mut App) -> bool {
        let sight = Sight { stage: &self.stage, survey: &self.survey };
        match cmd {
            ViewCmd::Shared(SharedCmd::Prune) => self.fsn.prune(vcx, sight, &self.picked),
            ViewCmd::Shared(SharedCmd::Unprune) => self.fsn.unprune(vcx, sight, &self.picked),
            ViewCmd::Shared(SharedCmd::Match(step)) => {
                let steps = ScapeMode::ruling(vcx.core.mode()).navigates_tree();
                self.jump(vcx, |_, beams, current| steps.then(|| beams.next_match(current, step)).flatten());
            }
            ViewCmd::Own(_) => match ScapeCmd::of(cmd) {
                // Flies to the bird's-eye view, or back to the overview when the camera is already there.
                Some(ScapeCmd::BirdsEye) => {
                    if let Some(mode) = ScapeMode::of(vcx.core.mode()) {
                        let overview = mode.overview(&self.stage.scene, self.paint.area);
                        self.rig.toggle_birds_eye(&self.stage.scene, overview, self.prefs.motion);
                        vcx.notify();
                    }
                }
                // The map is a setting the window flips.
                Some(ScapeCmd::Map) | None => return false,
            },
        }
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        Some(match cmd {
            ViewCmd::Shared(SharedCmd::Prune) => can_prune(&self.stage, &self.picked, vcx),
            ViewCmd::Shared(SharedCmd::Unprune) => self.fsn.can_unprune(vcx),
            ViewCmd::Shared(SharedCmd::Match(_)) => self.fx.beams.has_matches(vcx),
            ViewCmd::Own(_) => match ScapeCmd::of(cmd)? {
                ScapeCmd::BirdsEye => true,
                ScapeCmd::Map => ScapeMode::of(vcx.core.mode()) == Some(ScapeMode::Fsn),
            },
        })
    }

    fn checked(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        (ScapeCmd::of(cmd) == Some(ScapeCmd::BirdsEye)).then(|| is_landscape(vcx) && self.rig.in_birds_eye())
    }
}

/// The landscape's and the FSN view's own commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ScapeCmd {
    BirdsEye,
    /// The FSN view's map (a setting the window flips).
    Map,
}

filemar_view::view_commands!(ScapeCmd in crate::ID {
    [BirdsEye] = 0, "LandscapeBirdsEye", filemar_i18n::tr_mark!("cmd.landscape_birds_eye");
    [Map] = 1, "FsnMap", filemar_i18n::tr_mark!("cmd.fsn_map");
});

const CTRL_SHIFT: Modifiers = Modifiers::CTRL.plus(Modifiers::SHIFT);

/// The landscape's and the FSN view's commands in View menu order, with the FSN view's prune, unprune and match that
/// metro answers too.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[
    ScapeCmd::BirdsEye.spec().shortcut(Ks::new(CTRL_SHIFT, Key::E)).check(),
    SharedCmd::Prune.spec().shortcut(Ks::new(CTRL_SHIFT, Key::K)).context(&[ContextSlot::Items, ContextSlot::Picked]),
    SharedCmd::Unprune.spec().shortcut(Ks::new(CTRL_SHIFT, Key::L)).context(&[
        ContextSlot::Items,
        ContextSlot::Picked,
        ContextSlot::Look,
    ]),
    ScapeCmd::Map
        .spec()
        .shortcut(Ks::new(CTRL_SHIFT, Key::U))
        .toggles(filemar_view::setting_toggle!(super::PREFS, map)),
    SharedCmd::Match(Step::Next)
        .spec()
        .shortcut(Ks::new(Modifiers::CTRL, Key::G))
        .aliases(&[Ks::new(Modifiers::NONE, Key::F3)]),
    SharedCmd::Match(Step::Previous)
        .spec()
        .shortcut(Ks::new(CTRL_SHIFT, Key::G))
        .aliases(&[Ks::new(Modifiers::SHIFT, Key::F3)]),
];

impl ViewLife for Scape {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = crate::prefs::Prefs::read(vcx, cx);
        self.fsn.states.settings_changed();
        vcx.notify();
    }

    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(to) => self.leaving(vcx, &to.to_path()),
            ListChange::Applied(applied) => {
                let (key, pr) = (self.key(&vcx.read()), self.paint.projector(&self.rig.camera));
                let sight = Sight { stage: &self.stage, survey: &self.survey };
                self.fx.live.changes(&vcx.read(), (sight, key), (&pr, self.paint.area), applied);
            }
            ListChange::FoldersChanged(folders) => {
                if self.fx.live.folders_changed(&vcx.read(), self.survey.tree.is_some(), folders) {
                    self.survey.rescan();
                    vcx.notify();
                }
            }
            ListChange::Hidden => {}
        }
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        let Ok(scanned) = msg.downcast::<super::scan::Scanned>() else { return };
        let super::scan::Scanned { load, msg } = *scanned;
        match msg {
            super::scan::ScapeMsg::Tree(tree, tags) => self.set_tree(vcx, load, tree, tags),
            super::scan::ScapeMsg::Behind(behind) => self.survey.set_behind(vcx, load, behind),
        }
    }
}

impl ViewQueries for Scape {
    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<Row> {
        // A scene older than the view would name another item.
        if !self.paint.area.contains(p) || !self.stage.is_current(self.key(vcx)) {
            return None;
        }
        self.stage.row_of(vcx, self.pick(p)?)
    }

    fn filter_matches(&self, vcx: &ViewRead<'_>) -> Option<usize> {
        self.fx.beams.found(vcx)
    }

    /// The whole scene.
    fn chosen_rects(&self, _: &ViewRead<'_>) -> Vec<Rect> {
        vec![self.paint.area]
    }
}

impl ViewRename for Scape {
    fn rename_at(&self, vcx: &ViewRead<'_>, item: filemar_fs::listing::ItemIx) -> RenameAt {
        let (key, pr) = (self.key(vcx), self.paint.projector(&self.rig.camera));
        let height = filemar_ui_base::theme::metrics::LIST_ROW_HEIGHT - 4.0;
        RenameAt::in_view(self.stage.field_rect(key, item, &pr, self.paint.area, height))
    }
}

impl ItemTargets for Scape {
    fn picks(&self) -> bool {
        !self.picked.is_empty()
    }

    fn picked(&self, vcx: &ViewRead<'_>) -> Vec<Item> {
        self.picked.items(vcx, self.survey.tree.as_deref())
    }
}
