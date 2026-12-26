//! The timeline behind [`ListView`]; when it is left, its folder scan keeps running and its towers stay.

use super::Timeline;
use filemar_core::settings::ModeId;
use filemar_core::zoom::ZoomChange;
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::Row;
use filemar_fs::path::ItemPath;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cmd::{ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, RenameAt, TipId, ViewTip};
use filemar_view::view_roles::{
    ItemTargets, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::App;
use gpui::{Bounds, Hitbox, KeyDownEvent, Modifiers, Pixels, SharedString, Window};

impl ViewPaint for Timeline {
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

impl ViewKeys for Timeline {
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke) { KeyUse::Used } else { KeyUse::ListKeys }
    }

    /// Alt went down or up while the list has the focus: the spotlight follows (also over an unfocused list, by the
    /// next pointer move).
    fn modifiers(&mut self, vcx: &mut ViewMut<'_>, mods: Modifiers, _: &mut App) {
        self.alt(vcx, mods.alt);
    }
}

impl ViewDrop for Timeline {
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _: &mut App) -> DragOver {
        let target = vcx.grid_drop_target(p, dragged, |vcx, p| self.row_under(vcx, p));
        let row = vcx.core.viewport().drop_row();
        self.note_drop(vcx, row);
        DragOver { target, changed: false }
    }
}

impl ViewCommands for Timeline {
    /// The lane and cards scale, or the skyline spreads over the view again.
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, _: &mut App) -> bool {
        match change {
            ZoomChange::Step(step) => self.zoom_step(vcx, step),
            ZoomChange::Reset => self.zoom_reset(vcx),
        }
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, change: ZoomChange) -> Option<bool> {
        Some(match change {
            ZoomChange::Step(_) => true,
            ZoomChange::Reset => self.zoomed(),
        })
    }

    /// Its toggle (a setting, flipped by the window) applies while it is shown.
    fn command_state(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        TimelineCmd::of(cmd).map(|TimelineCmd::Vertical| true)
    }
}

impl ViewLife for Timeline {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = crate::prefs::Prefs::read(vcx, cx);
        vcx.notify();
    }

    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => self.changes(vcx, applied),
            ListChange::FoldersChanged(_) | ListChange::Hidden => {}
        }
    }

    fn enter(&mut self, _: &mut ViewMut<'_>, _: ModeId) {
        self.entered();
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(scan) = msg.downcast::<super::scan::Scanned>() {
            let super::scan::Scanned { key, counted } = *scan;
            self.set_folders(vcx, key, counted);
        }
    }
}

impl ViewQueries for Timeline {
    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<Row> {
        self.row_under(vcx, p)
    }

    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, mark) = self.mark_tip(vcx)?;
        let id = TipId::new(super::ID, mark.piece(self.towers.placed));
        Some(ViewTip { rect, id, text: SharedString::from(self.mark_tip_text()) })
    }

    fn item_tip(&self, vcx: &ViewRead<'_>, item: ItemIx) -> SharedString {
        SharedString::from(self.tip_text(vcx, item))
    }

    fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        self.status_line(vcx)
    }

    /// The unit of the towers, once there are towers (the status line names it).
    fn hash_status(&self, vcx: &ViewRead<'_>, mut h: &mut dyn std::hash::Hasher) {
        std::hash::Hash::hash(&self.unit(vcx), &mut h);
    }

    /// The whole scene.
    fn chosen_rects(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        vec![vcx.core.viewport().body()]
    }
}

impl ViewRename for Timeline {
    fn rename_at(&self, vcx: &ViewRead<'_>, item: filemar_fs::listing::ItemIx) -> RenameAt {
        RenameAt::in_view(self.field_rect(vcx, item, filemar_ui_base::theme::metrics::LIST_ROW_HEIGHT - 4.0))
    }
}

impl ItemTargets for Timeline {}

/// The timeline's commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TimelineCmd {
    /// The vertical timeline (a setting the window flips).
    Vertical,
}

filemar_view::view_commands!(TimelineCmd in crate::ID {
    [Vertical] = 0, "TimelineVertical", filemar_i18n::tr_mark!("cmd.timeline_vertical");
});

/// The timeline's commands in View menu order.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[TimelineCmd::Vertical
    .spec()
    .toggles(filemar_view::setting_toggle!(super::PREFS, orientation is Orientation::Vertical))];
