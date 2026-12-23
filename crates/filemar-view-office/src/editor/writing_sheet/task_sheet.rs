//! The upright sheet of a task: its pins above, the title, what a symbol folds out, the notes, and at the right edge the
//! symbols, each with a word below: what is set, or else what it is for.

use super::{Drawer, SheetEditor, ruled};
use crate::board::paper::{INK, WHITE};
use crate::dates::short_day;
use crate::editor::parts::{BUTTON_TEXT, Choice, SIDE, Symbol, button, button_over};
use crate::editor::subject::Written;
use crate::keeper::keeper;
use crate::model::{Office, Status, Task};
use crate::wording::status_name;
use filemar_core::tags::ItemTags;
use filemar_i18n::t;
use filemar_ui_base::color::{RgbExt as _, hex, hex_alpha};
use gpui::{
    Context, Div, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, px, relative,
};

/// The symbols, from above.
const RAIL: [Drawer; 7] =
    [Drawer::Project, Drawer::Status, Drawer::Day, Drawer::Time, Drawer::Due, Drawer::Reminder, Drawer::Recurrence];
/// The size of the symbols.
const SYMBOL: f32 = 24.0;

impl Drawer {
    fn symbol(self, status: Status) -> Symbol {
        match self {
            Drawer::Project => Symbol::Project,
            Drawer::Status => Symbol::Status(status),
            Drawer::Day => Symbol::Day,
            Drawer::Time => Symbol::Time,
            Drawer::Due => Symbol::Due,
            Drawer::Reminder => Symbol::Reminder,
            Drawer::Recurrence => Symbol::Recurrence,
            Drawer::PauseEnd => Symbol::Status(Status::Paused { until: None }),
        }
    }

    /// What it is for.
    fn name(self) -> &'static str {
        match self {
            Drawer::Project => t("office.symbol_project"),
            Drawer::Status => t("office.about_status"),
            Drawer::Day => t("office.symbol_day"),
            Drawer::Time => t("office.symbol_time"),
            Drawer::Due => t("office.about_due"),
            Drawer::Reminder => t("office.symbol_reminder"),
            Drawer::Recurrence => t("office.symbol_repeat"),
            Drawer::PauseEnd => t("office.paused_until"),
        }
    }

    /// What is set.
    fn value(self, written: &Written, task: &Task, office: &Office) -> Option<String> {
        let appointment = task.schedule.appointment();
        match self {
            Drawer::Project => Some(office.project(task.project()?)?.name.to_string()),
            Drawer::Status => (written.status != Status::None).then(|| status_name(written.status).to_owned()),
            Drawer::Day => appointment.map(|a| short_day(a.day())),
            Drawer::Time => appointment?.slot.map(|slot| slot.start().to_string()),
            Drawer::Due => written.due.map(short_day),
            Drawer::Reminder => appointment?.reminder.map(|reminder| super::reminder_name(reminder).to_owned()),
            Drawer::Recurrence => {
                appointment?.recurrence.map(|recurrence| super::recurrence_name(recurrence).to_owned())
            }
            Drawer::PauseEnd => match written.status {
                Status::Paused { until } => until.map(short_day),
                Status::None | Status::Planned | Status::InProgress | Status::Waiting | Status::Done => None,
            },
        }
    }
}

impl SheetEditor {
    pub(super) fn task_sheet(
        &self,
        written: &Written,
        task: &Task,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        const EDGE: f32 = 12.0;
        const TITLE: f32 = 26.0;
        let title = ruled(&self.title, 2.0, hex(0x8D8D95), window, cx)
            .flex_none()
            .text_size(px(TITLE))
            .line_height(relative(1.36))
            .font_weight(FontWeight::BOLD)
            .child(div().flex().flex_1().min_w_0().py(px(2.0)).child(self.title.clone()));
        let drawer = self.drawer.map(|drawer| {
            div().flex_none().rounded(px(6.0)).bg(SIDE).p(px(12.0)).child(self.drawer(
                drawer,
                written,
                Some(task),
                window,
                cx,
            ))
        });
        let body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(16.0))
            .child(self.pins(&written.tags, cx))
            .child(title)
            .children(drawer)
            .child(self.note_rows(written.color, window, cx));
        div()
            .size_full()
            .flex()
            .bg(WHITE)
            .border_l(px(EDGE))
            .border_color(written.color)
            .child(body)
            .child(self.rail(written, task, cx))
    }

    /// One pin of each tag; those stuck in the sheet have a ring.
    fn pins(&self, tags: &ItemTags, cx: &mut Context<Self>) -> Div {
        const PLACE: f32 = 36.0;
        const HEAD: f32 = 20.0;
        let pins = self.tags.iter().enumerate().map(|(index, def)| {
            let ring = if tags.contains(&def.id()) { INK.into() } else { gpui::transparent_black() };
            button(("pin", index), Choice::Open, self.switch_tag(def.id(), cx))
                .size(px(PLACE))
                .rounded_full()
                .border_3()
                .border_color(ring)
                .child(div().size(px(HEAD)).rounded_full().bg(def.color.to_rgba()))
        });
        div().flex_none().flex().flex_wrap().gap(px(4.0)).children(pins)
    }

    fn rail(&self, written: &Written, task: &Task, cx: &mut Context<Self>) -> Div {
        const WIDTH: f32 = 104.0;
        const EDGE: f32 = 6.0;
        const PLACE: f32 = 66.0;
        const NAME: f32 = 13.0;
        const HOVER: gpui::Rgba = hex_alpha(0x000000, 0.07);
        /// For what is not set.
        const UNSET: gpui::Rgba = hex(0x45454B);
        let bin = button_over("bin", HOVER, self.throw_away(cx))
            .flex_col()
            .w_full()
            .h(px(56.0))
            .gap(px(2.0))
            .text_size(px(BUTTON_TEXT))
            .font_weight(FontWeight::SEMIBOLD)
            .child(Symbol::Bin.sized(SYMBOL, INK))
            .child(t("office.throw_away"));
        let office = keeper(cx).office(cx);
        let below = |text: String| div().max_w_full().truncate().text_size(px(NAME)).child(SharedString::from(text));
        let symbols = RAIL.into_iter().enumerate().map(|(index, drawer)| {
            let open = cx.listener(move |this: &mut Self, _, window, cx| this.open_drawer(drawer, window, cx));
            let value = drawer.value(written, task, office);
            let is_open = self.drawer == Some(drawer);
            let weight = if value.is_some() { FontWeight::BOLD } else { FontWeight::MEDIUM };
            let ink = match &value {
                _ if is_open => WHITE,
                Some(_) => INK,
                None => UNSET,
            };
            let place = button_over(("symbol", index), if is_open { INK } else { HOVER }, open);
            let place = if is_open { place.bg(INK) } else { place };
            place
                .flex_col()
                .w_full()
                .h(px(PLACE))
                .px(px(2.0))
                .gap(px(3.0))
                .text_color(ink)
                .font_weight(weight)
                .child(drawer.symbol(written.status).sized(SYMBOL, ink))
                .child(below(value.unwrap_or_else(|| drawer.name().to_owned())))
        });
        div()
            .flex_none()
            .w(px(WIDTH))
            .p(px(EDGE))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .bg(SIDE)
            .children(symbols)
            .child(div().flex_1())
            .child(bin)
    }
}
