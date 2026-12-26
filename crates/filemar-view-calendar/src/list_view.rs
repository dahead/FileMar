//! The calendar behind [`ListView`].

use super::Calendar;
use filemar_fs::listing::{DateKind, Row};
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::scan_job::OfRun;
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_parts;
use filemar_view::view_roles::{DragOver, FrameInfo, KeyUse, ListChange, RenameAt, TipId, ViewTip};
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
        let Some(CalendarCmd::Date(kind)) = CalendarCmd::of(cmd) else { return false };
        vcx.host().change_views(cx, &mut |views| super::PREFS.change(views, |p| p.date = kind));
        true
    }

    fn command_state(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        CalendarCmd::of(cmd).map(|_| true)
    }

    fn checked(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        let CalendarCmd::Date(kind) = CalendarCmd::of(cmd)?;
        Some(self.date_kind() == kind)
    }
}

/// The calendar's commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CalendarCmd {
    /// The date the calendar counts by.
    Date(DateKind),
}

filemar_view::view_commands!(CalendarCmd in crate::ID {
    [Date(DateKind::Modified)] = 0, "CalendarDate(Modified)", filemar_i18n::tr_mark!("common.date_modified");
    [Date(DateKind::Created)] = 1, "CalendarDate(Created)", filemar_i18n::tr_mark!("common.date_created");
    [Date(DateKind::Accessed)] = 2, "CalendarDate(Accessed)", filemar_i18n::tr_mark!("common.date_accessed");
});

/// The calendar's commands: the date it counts by, in a submenu.
pub(super) const COMMANDS: &[ViewCmdSpec] =
    &[date(DateKind::Modified), date(DateKind::Created), date(DateKind::Accessed)];

const fn date(kind: DateKind) -> ViewCmdSpec {
    CalendarCmd::Date(kind)
        .spec()
        .submenu(filemar_view::view_submenu::ViewSubmenu::CalendarDate)
        .check()
        .context(&[ContextSlot::Look])
}

impl ViewLife for Calendar {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = super::PREFS.get(vcx.host().view_sections(cx));
        vcx.notify();
    }

    fn on_change(&mut self, _vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _cx: &mut App) {
        match change {
            ListChange::Leaving(_) => {}
            ListChange::Applied(applied) => self.changes(!applied.is_empty()),
            ListChange::FoldersChanged(_) | ListChange::Hidden => {}
        }
    }

    /// Stops the walk of the disk; the table stays.
    fn leave(&mut self, _: &mut ViewMut<'_>, _: &mut Window) {
        self.stop_walk();
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        if let Ok(msg) = msg.downcast::<OfRun<super::CalendarMsg>>() {
            self.take_msg(vcx, *msg);
        }
    }
}

impl ViewQueries for Calendar {
    fn row_at(&self, _: &ViewRead<'_>, _: V2) -> Option<Row> {
        None
    }

    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        self.menu_anchor(vcx)
    }

    fn chosen_rects(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        self.chosen_pieces(vcx)
    }

    fn origin(&self, vcx: &ViewRead<'_>) -> V2 {
        view_parts::body_origin(vcx)
    }

    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> {
        let at = self.tip_at(vcx)?;
        let id = TipId::new(super::ID, at.tip.piece());
        Some(ViewTip { rect: at.rect, id, text: SharedString::from(self.tip_text(vcx)) })
    }

    fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        self.status_line(vcx)
    }
}

impl ViewRename for Calendar {
    fn rename_at(&self, vcx: &ViewRead<'_>, item: filemar_fs::listing::ItemIx) -> RenameAt {
        RenameAt::in_view(self.field_rect(vcx, item))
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
