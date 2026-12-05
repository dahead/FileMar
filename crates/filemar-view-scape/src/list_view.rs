//! The landscape and FSN view behind [`ListView`]; when it is left, its scan keeps running and its scene stays, so
//! switching back shows it at once. Each role forwards to the part that does the work.

use super::camera::overview_pose;
use super::fsn::can_prune;
use super::picked::drop_target;
use super::{FSN, Scape, Sight, is_landscape};
use filemar_core::step::Step;
use filemar_core::zoom::ZoomStep;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::V2;
use filemar_ui_base::keys::{Key, KeyboardShortcut as Ks, Modifiers};
use filemar_view::view_cmd::ViewCmd;
use filemar_view::view_cmd::{ContextSlot, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange};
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
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, cx: &mut App) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke, cx) { KeyUse::Used } else { KeyUse::ListKeys }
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
        let (target, platform) = drop_target(vcx, Sight { stage: &self.stage, survey: &self.survey }, b, dragged);
        if let Some(platform) = platform {
            self.drops.set_drop(Some(platform));
            let hint = Sight { stage: &self.stage, survey: &self.survey }.drop_hint(&vcx.read(), platform);
            self.fx.live.note_drop(hint);
        }
        DragOver { target, changed: self.drops.drop() != before }
    }

    /// The drag left: no platform rises; returns whether one did.
    fn drag_left(&mut self, _: &mut ViewMut<'_>, _: &mut App) -> bool {
        self.drops.take_drop()
    }
}

impl ViewCommands for Scape {
    /// The camera moves forward or back.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep, _: &mut App) -> bool {
        self.rig.dolly(match step {
            ZoomStep::In => 1.0,
            ZoomStep::Out => -1.0,
        });
        vcx.notify();
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, _: ZoomStep) -> Option<bool> {
        Some(true)
    }

    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, cx: &mut App) -> bool {
        match cmd {
            // Flies to the bird's-eye view, or back to the overview when the camera is already there.
            BIRDS_EYE => {
                if is_landscape(&vcx.read()) {
                    let overview = overview_pose(&self.stage.scene, self.paint.area, vcx.core.mode() == FSN);
                    self.rig.toggle_birds_eye(&self.stage.scene, overview, vcx.host().settings(cx));
                    vcx.notify();
                }
            }
            PRUNE => self.fsn.prune(vcx, Sight { stage: &self.stage, survey: &self.survey }, &self.picked),
            UNPRUNE => self.fsn.unprune(vcx, Sight { stage: &self.stage, survey: &self.survey }, &self.picked),
            c if c.is(MATCH) => {
                let fsn = vcx.core.mode() == FSN;
                self.jump(vcx, cx, |_, beams, current| fsn.then(|| beams.next_match(current, c.step())).flatten());
            }
            _ => return false,
        }
        true
    }

    fn command_state(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        Some(match cmd {
            BIRDS_EYE => true,
            MAP => vcx.core.mode() == FSN,
            PRUNE => can_prune(&self.stage, &self.picked, vcx),
            UNPRUNE => self.fsn.can_unprune(vcx),
            c if c.is(MATCH) => self.fx.beams.has_matches(vcx),
            _ => return None,
        })
    }

    fn checked(&self, vcx: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        (cmd == BIRDS_EYE).then(|| is_landscape(vcx) && self.rig.in_birds_eye())
    }
}

const CTRL_SHIFT: Modifiers = Modifiers::CTRL.plus(Modifiers::SHIFT);

/// The landscape's and the FSN view's commands (metro answers the FSN view's prune, unprune and match too).
pub(super) const COMMANDS: &[ViewCmdSpec] = &[
    ViewCmdSpec::new(BIRDS_EYE, "LandscapeBirdsEye", filemar_i18n::tr_mark!("cmd.landscape_birds_eye"))
        .shortcut(Ks::new(CTRL_SHIFT, Key::E))
        .check(),
    ViewCmdSpec::new(PRUNE, "FsnPrune", filemar_i18n::tr_mark!("cmd.fsn_prune"))
        .shortcut(Ks::new(CTRL_SHIFT, Key::K))
        .context(&[ContextSlot::Items, ContextSlot::Picked]),
    ViewCmdSpec::new(UNPRUNE, "FsnUnprune", filemar_i18n::tr_mark!("cmd.fsn_unprune"))
        .shortcut(Ks::new(CTRL_SHIFT, Key::L))
        .context(&[ContextSlot::Items, ContextSlot::Picked, ContextSlot::Look]),
    ViewCmdSpec::new(MAP, "FsnMap", filemar_i18n::tr_mark!("cmd.fsn_map"))
        .shortcut(Ks::new(CTRL_SHIFT, Key::U))
        .toggles(filemar_view::setting_toggle!(super::PREFS, map)),
    ViewCmdSpec::new(MATCH.toward(Step::Next), "FsnMatch(true)", filemar_i18n::tr_mark!("cmd.fsn_next_match"))
        .shortcut(Ks::new(Modifiers::CTRL, Key::G))
        .aliases(&[Ks::new(Modifiers::NONE, Key::F3)]),
    ViewCmdSpec::new(MATCH.toward(Step::Previous), "FsnMatch(false)", filemar_i18n::tr_mark!("cmd.fsn_previous_match"))
        .shortcut(Ks::new(CTRL_SHIFT, Key::G))
        .aliases(&[Ks::new(Modifiers::SHIFT, Key::F3)]),
];

const BIRDS_EYE: ViewCmd = ViewCmd::new("landscape_birds_eye");
/// The FSN view's map (a setting the window flips).
const MAP: ViewCmd = ViewCmd::new("fsn_map");
const PRUNE: ViewCmd = ViewCmd::new("fsn_prune");
const UNPRUNE: ViewCmd = ViewCmd::new("fsn_unprune");
/// The next or previous match (made by `ViewCmd::toward`).
const MATCH: ViewCmd = ViewCmd::new("fsn_match");

impl ViewLife for Scape {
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
        }
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, run: u64, msg: ViewMsg, _: &mut App) {
        match msg.downcast::<super::scan::ScapeMsg>().map(|m| *m) {
            Ok(super::scan::ScapeMsg::Tree(tree, tags)) => self.set_tree(vcx, run, tree, tags),
            Ok(super::scan::ScapeMsg::Behind(behind)) => self.survey.set_behind(vcx, run, behind),
            Err(_) => {}
        }
    }
}

impl ViewQueries for Scape {
    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        // A scene older than the view would name another item.
        if !self.paint.area.contains(p) || !self.stage.is_current(self.key(vcx)) {
            return None;
        }
        self.stage.row_of(vcx, self.pick(p)?)
    }

    fn filter_matches(&self, vcx: &ViewRead<'_>) -> Option<usize> {
        self.fx.beams.found(vcx)
    }
}

impl ViewRename for Scape {
    fn rename_rect(
        &self,
        vcx: &ViewRead<'_>,
        item: filemar_fs::listing::ItemIx,
    ) -> Option<Option<filemar_ui_base::geom::Rect>> {
        let (key, pr) = (self.key(vcx), self.paint.projector(&self.rig.camera));
        let height = filemar_ui_base::theme::metrics::LIST_ROW_HEIGHT - 4.0;
        Some(self.stage.field_rect(key, item, &pr, self.paint.area, height))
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
