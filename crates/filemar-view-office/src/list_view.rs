//! The office behind `ListView`. It shows none of the folder's items, so no command may act on them unseen: it names
//! no targets, takes no drops into the folder and has no row under the pointer. Files dropped on a project are
//! clipped to it, and those dropped on the desk lie there then.

use crate::OfficeView;
use crate::clip::{Clip, LayDown};
use crate::desk::Handling;
use crate::prefs::PREFS;
use filemar_core::settings::ModeId;
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::item_targets::{TargetSource, Targets};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_roles::{
    DragOver, DropTaker, ItemTargets, RenameAt, ViewCommands, ViewDrop, ViewLife, ViewQueries, ViewRename,
};
use gpui::{App, Pixels, Point, Window};
use std::rc::Rc;

impl ViewDrop for OfficeView {
    fn taker_at(&self, vcx: &ViewRead<'_>, p: V2, cx: &App) -> Option<Rc<dyn DropTaker>> {
        let area = vcx.core.viewport().body();
        if self.editor.is_some() || self.desk.handling() == Handling::Placing || !area.contains(p) {
            return None;
        }
        let sight = self.sight(p, area)?;
        let clip = Clip::to(self.project_along(sight, cx)?, vcx.host().path_case(), cx)?;
        Some(match self.desk_spot_along(sight) {
            Some(spot) => Rc::new(LayDown { clip, spot }),
            None => Rc::new(clip),
        })
    }

    fn drag_over(&mut self, _: &mut ViewMut<'_>, _: V2, _: &[ItemPath], _: &mut App) -> DragOver {
        DragOver { target: None, changed: false }
    }
}

impl ViewCommands for OfficeView {}

impl ViewLife for OfficeView {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        let prefs = vcx.host().prefs(cx);
        self.motion = prefs.motion;
        let office = PREFS.get(vcx.host().view_sections(cx));
        self.desk.set_up(office.desk);
        self.board.set_up(office, prefs.tags.clone());
        vcx.notify();
    }

    fn enter(&mut self, _: &mut ViewMut<'_>, _: ModeId) {
        self.viewer = Default::default();
        self.pointer = Default::default();
        self.unrest = Default::default();
    }

    fn leave(&mut self, _: &mut ViewMut<'_>, _: &mut Window) {
        self.room.leave();
        self.calendar = Default::default();
        self.board.leave();
        self.documents = Default::default();
        self.pad = Default::default();
        self.pictures = Default::default();
        self.free_click = false;
        self.computer = Default::default();
        self.grip = None;
        self.desk.leave();
        self.chosen = None;
        self.clicked = None;
        self.turning = None;
        self.carried_from = None;
        self.next_look = None;
        self.to_visit = None;
        self.to_show = None;
        self.looked_for = None;
        self.editor = None;
        self.to_open = None;
        self.frame = None;
    }
}

impl ViewQueries for OfficeView {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<Row> {
        None
    }

    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        Some(vcx.core.viewport().body().center().to_point())
    }

    /// The whole scene.
    fn chosen_rects(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        vec![vcx.core.viewport().body()]
    }
}

impl ItemTargets for OfficeView {
    fn targets(&self, vcx: &ViewRead<'_>) -> Targets {
        Targets { items: Vec::new(), folder: vcx.core.place().cloned(), source: TargetSource::View }
    }
}

impl ViewRename for OfficeView {
    fn rename_at(&self, _: &ViewRead<'_>, _: ItemIx) -> RenameAt {
        RenameAt::Hidden
    }
}
