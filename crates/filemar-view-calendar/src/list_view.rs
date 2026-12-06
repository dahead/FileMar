//! The calendar behind [`ListView`].

use super::Calendar;
use crate::model::DateKind;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::V2;
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, ViewTip};
use filemar_view::view_roles::{
    ItemTargets, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries, ViewRename,
};
use gpui::App;
use gpui::{Bounds, Hitbox, KeyDownEvent, Pixels, Point, SharedString, Window};

impl ViewPaint for Calendar {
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

impl ViewKeys for Calendar {
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        if self.key_pressed(vcx, &e.keystroke) { KeyUse::Used } else { KeyUse::ListKeys }
    }
}

impl ViewDrop for Calendar {
    /// The whole calendar takes drops into its folder.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, _: &[ItemPath], _: &mut App) -> DragOver {
        view_parts::drop_into_shown(vcx, p)
    }
}

impl ViewCommands for Calendar {
    /// The date the calendar counts by (a setting every calendar follows at its next paint).
    fn command(&mut self, vcx: &mut ViewMut<'_>, cmd: ViewCmd, cx: &mut App) -> bool {
        let Some(kind) = date_kind(cmd) else { return false };
        vcx.host().change_views(cx, &mut |views| super::PREFS.change(views, |p| p.date = kind));
        true
    }

    fn command_state(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        cmd.is(DATE).then_some(true)
    }

    fn checked(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        date_kind(cmd).map(|kind| self.date_kind() == kind)
    }
}

/// The date the calendar counts by (its argument: the index in [`DateKind::ALL`]).
const DATE: ViewCmd = ViewCmd::new("calendar_date");

/// The calendar's commands: the date it counts by, in a submenu.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[
    date(0, "CalendarDate(Modified)", filemar_i18n::tr_mark!("common.date_modified")),
    date(1, "CalendarDate(Created)", filemar_i18n::tr_mark!("common.date_created")),
    date(2, "CalendarDate(Accessed)", filemar_i18n::tr_mark!("common.date_accessed")),
];

const fn date(kind: u8, key: &'static str, label: &'static str) -> ViewCmdSpec {
    ViewCmdSpec::new(DATE.with(kind), key, label)
        .submenu(filemar_view::view_submenu::ViewSubmenu::CalendarDate)
        .check()
        .context(&[ContextSlot::Look])
}

/// The date kind command `cmd` chooses, if it is [`DATE`].
fn date_kind(cmd: ViewCmd) -> Option<DateKind> {
    cmd.is(DATE).then(|| DateKind::ALL.get(usize::from(cmd.arg)).copied()).flatten()
}

impl ViewLife for Calendar {
    fn on_change(&mut self, _vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _cx: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => self.changes(!applied.is_empty()),
            ListChange::FoldersChanged(_) => {}
        }
    }

    /// Stops the walk of the disk; the table stays.
    fn leave(&mut self, _: &mut ViewMut<'_>, _: &mut Window) {
        self.stop_walk();
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, run: u64, msg: ViewMsg, _: &mut App) {
        if let Ok(msg) = msg.downcast::<super::CalendarMsg>() {
            self.take_msg(vcx, run, *msg);
        }
    }
}

impl ViewQueries for Calendar {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<usize> {
        None
    }

    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        self.menu_anchor(vcx)
    }

    fn origin(&self, vcx: &ViewRead<'_>) -> (f32, f32) {
        view_parts::body_origin(vcx)
    }

    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let (rect, key) = self.tip_spot(vcx)?;
        Some(ViewTip { rect, id: ("calendar_tip", key as usize), text: SharedString::from(self.tip_text(vcx)) })
    }

    fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        self.status_line(vcx)
    }
}

impl ViewRename for Calendar {
    fn rename_rect(
        &self,
        vcx: &ViewRead<'_>,
        item: filemar_fs::listing::ItemIx,
    ) -> Option<Option<filemar_ui_base::geom::Rect>> {
        Some(self.field_rect(vcx, item))
    }
}

impl ItemTargets for Calendar {
    fn picks(&self) -> bool {
        self.has_picks()
    }

    fn picked(&self, _: &ViewRead<'_>) -> Vec<Item> {
        self.picked_paths()
    }
}
