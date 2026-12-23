//! The card of a project, lying on its side: the name in a broad head of the project's color, the description and the
//! tags at the left, and at the right the status and what there is to know: when it is due, how far its tasks are, how
//! many files it has and how long was worked on it.

use super::{Drawer, SheetEditor, Writing};
use crate::board::paper::{INK, SOFT_INK, WHITE};
use crate::dates::{away, today, weekday_and_long_day};
use crate::editor::parts::{BUTTON_TEXT, Choice, Symbol, button, button_over};
use crate::editor::subject::Written;
use crate::keeper::keeper;
use crate::model::{Board, Project, Status, TaskTally};
use crate::wording::{length_text, tally_text};
use filemar_fs::day::Day;
use filemar_i18n::{t, tn};
use filemar_ui_base::color::{RgbExt as _, RgbaExt as _, hex, hex_alpha};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative,
};

/// The ground of the right side.
const RIGHT: Rgba = hex(0xF1F1F3);
/// The lines between the facts, and what is left of the tasks.
const LINE: Rgba = hex(0xCFCFD5);
const LINK: Rgba = hex(0x0F55B8);

/// A line that says one thing about the project.
struct Fact {
    symbol: Symbol,
    what: SharedString,
    /// Said more softly behind it.
    more: Option<SharedString>,
}

impl Fact {
    fn row(self) -> Div {
        const SYMBOL: f32 = 24.0;
        let more = self.more.map(|more| div().flex_none().text_color(SOFT_INK).child(more));
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .w_full()
            .h(px(54.0))
            .px(px(6.0))
            .border_t(px(1.5))
            .border_color(LINE)
            .text_size(px(BUTTON_TEXT))
            .child(self.symbol.sized(SYMBOL, INK))
            .child(
                div().flex_1().min_w_0().truncate().text_size(px(18.0)).font_weight(FontWeight::BOLD).child(self.what),
            )
            .children(more)
    }

    /// The row with a word at its end that says what a click does.
    fn link(
        self,
        id: impl Into<ElementId>,
        word: &'static str,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let word = div().flex_none().text_color(LINK).font_weight(FontWeight::SEMIBOLD).child(word);
        self.row()
            .child(word)
            .id(id)
            .cursor_pointer()
            .hover(|style| style.bg(hex_alpha(0x000000, 0.05)))
            .on_click(click)
    }
}

fn heading(text: &'static str) -> Div {
    div().flex_none().pb(px(8.0)).text_size(px(15.0)).font_weight(FontWeight::BOLD).child(text)
}

impl SheetEditor {
    pub(super) fn project_card(
        &self,
        written: &Written,
        project: &Project,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        const RIGHT_WIDTH: f32 = 400.0;
        let left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .px(px(28.0))
            .py(px(20.0))
            .child(heading(t("office.about_notes")))
            .child(self.note_rows(written.color, window, cx))
            .child(heading(t("office.tags_give_color")).pt(px(14.0)))
            .child(self.named_pins(written, cx));
        let right = div()
            .flex_none()
            .w(px(RIGHT_WIDTH))
            .flex()
            .flex_col()
            .px(px(22.0))
            .py(px(20.0))
            .bg(RIGHT)
            .child(heading(t("office.about_status")))
            .child(self.status_buttons(written, cx).grid_cols(3))
            .child(
                div().flex_1().min_h_0().pt(px(14.0)).flex().flex_col().child(self.facts(written, project, window, cx)),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(WHITE)
            .child(self.head(written, project, cx))
            .child(div().flex_1().min_h_0().flex().child(left).child(right))
    }

    fn head(&self, written: &Written, project: &Project, cx: &mut Context<Self>) -> Div {
        const HEIGHT: f32 = 112.0;
        const NAME: f32 = 48.0;
        const STAR: f32 = 38.0;
        let ink = written.color.text_on();
        let (id, on) = (project.id(), project.favorite);
        let switch = cx.listener(move |this: &mut Self, _, _, cx| {
            this.edit_office(cx, |office| {
                if let Some(project) = office.project_mut(id) {
                    project.favorite = !on;
                }
            });
        });
        let star = if on { Symbol::Favorite } else { Symbol::NoFavorite };
        div()
            .flex_none()
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(28.0))
            .pr(px(22.0))
            .bg(written.color)
            .text_color(ink)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(NAME))
                    .line_height(relative(1.4))
                    .font_weight(FontWeight::BOLD)
                    .child(self.title.clone()),
            )
            .child(
                button_over("favorite", hex_alpha(0xFFFFFF, 0.2), switch).size(px(56.0)).child(star.sized(STAR, ink)),
            )
    }

    /// One pin of each tag with its name; those of the project stand on a dark ground.
    fn named_pins(&self, written: &Written, cx: &mut Context<Self>) -> Div {
        const HEAD: f32 = 20.0;
        let pins = self.tags.iter().enumerate().map(|(index, def)| {
            let switch = self.switch_tag(def.id(), cx);
            let pin = if written.tags.contains(&def.id()) {
                button_over(("pin", index), INK, switch).bg(INK).text_color(WHITE)
            } else {
                button(("pin", index), Choice::Open, switch)
            };
            pin.h(px(36.0))
                .pl(px(7.0))
                .pr(px(10.0))
                .gap(px(7.0))
                .text_size(px(BUTTON_TEXT))
                .font_weight(FontWeight::MEDIUM)
                .child(div().size(px(HEAD)).rounded_full().bg(def.color.to_rgba()))
                .child(def.name.to_string())
        });
        div().flex_none().flex().flex_wrap().gap(px(4.0)).children(pins)
    }

    /// What is known of the project, or the days to choose one of them anew.
    fn facts(&self, written: &Written, project: &Project, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let facts = div().flex_1().min_h_0().flex().flex_col();
        let pause = match written.status {
            Status::Paused { until } => Some(self.pause_fact(until, cx)),
            Status::None | Status::Planned | Status::InProgress | Status::Waiting | Status::Done => None,
        };
        match self.drawer {
            Some(Drawer::PauseEnd) => {
                facts.children(pause).child(self.drawer(Drawer::PauseEnd, written, None, window, cx)).into_any_element()
            }
            Some(Drawer::Due) => facts
                .child(self.due_fact(written.due, cx))
                .child(self.drawer(Drawer::Due, written, None, window, cx))
                .into_any_element(),
            // The others are on the sheets of tasks.
            None | Some(_) => facts
                .children(pause)
                .child(self.due_fact(written.due, cx))
                .child(self.tasks_fact(project, written.color, cx))
                .child(self.files_fact(project, cx))
                .child(self.times_fact(project, cx))
                .child(div().flex_1())
                .child(self.bin(cx))
                .into_any_element(),
        }
    }

    /// A fact that folds out the days to change it.
    fn day_fact(&self, drawer: Drawer, fact: Fact, cx: &mut Context<Self>) -> Stateful<Div> {
        let word = if self.drawer == Some(drawer) { t("office.fold_in") } else { t("office.change") };
        let open = cx.listener(move |this: &mut Self, _, window, cx| this.open_drawer(drawer, window, cx));
        fact.link("day", word, open).flex_none()
    }

    fn due_fact(&self, due: Option<Day>, cx: &mut Context<Self>) -> Stateful<Div> {
        let what = due.map_or_else(|| t("office.not_due").to_owned(), weekday_and_long_day);
        let more = due.filter(|_| self.drawer.is_none()).map(|due| away(due, today()).into());
        self.day_fact(Drawer::Due, Fact { symbol: Symbol::Due, what: what.into(), more }, cx)
    }

    fn pause_fact(&self, until: Option<Day>, cx: &mut Context<Self>) -> Stateful<Div> {
        let what = until.map_or_else(|| t("office.paused_open").to_owned(), weekday_and_long_day);
        let symbol = Symbol::Status(Status::Paused { until });
        let fact = Fact { symbol, what: what.into(), more: Some(t("office.paused_until").into()) };
        let word = if self.drawer == Some(Drawer::PauseEnd) { t("office.fold_in") } else { t("office.change") };
        let open = cx.listener(|this: &mut Self, _, window, cx| this.open_drawer(Drawer::PauseEnd, window, cx));
        fact.link("pause", word, open).flex_none()
    }

    fn tasks_fact(&self, project: &Project, color: Rgba, cx: &App) -> Div {
        let tasks: TaskTally = keeper(cx).office(cx).tally(Board::Project(project.id()));
        let done = div().h_full().w(relative(tasks.share_done())).bg(color);
        let bar = div().flex_none().w(px(120.0)).h(px(14.0)).bg(LINE).child(done);
        Fact { symbol: Symbol::Tasks, what: tally_text(tasks).into(), more: None }.row().child(bar)
    }

    fn files_fact(&self, project: &Project, cx: &mut Context<Self>) -> Stateful<Div> {
        let what = tn!("office.pc_file_count", project.files.iter().len());
        let show = cx.listener(|this: &mut Self, _, window, _| this.finish(Writing::ToDesk, window));
        Fact { symbol: Symbol::Project, what: what.into(), more: None }.link("files", t("office.show_on_desk"), show)
    }

    fn times_fact(&self, project: &Project, cx: &mut Context<Self>) -> Stateful<Div> {
        let what = length_text(project.times.total());
        let id = project.id();
        let change = cx.listener(move |this: &mut Self, _, window, _| this.finish(Writing::ToTimes(id), window));
        Fact { symbol: Symbol::Time, what: what.into(), more: Some(t("office.about_times").into()) }.link(
            "times",
            t("office.change"),
            change,
        )
    }

    fn bin(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        button("bin", Choice::Open, self.throw_away(cx))
            .self_end()
            .h(px(40.0))
            .px(px(10.0))
            .gap(px(8.0))
            .text_size(px(BUTTON_TEXT))
            .font_weight(FontWeight::SEMIBOLD)
            .child(Symbol::Bin.sized(24.0, INK))
            .child(t("office.throw_away"))
    }
}
