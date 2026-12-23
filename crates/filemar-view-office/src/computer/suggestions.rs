//! The computer's page with what filemar suggests ([`Suggestions`]): each message says what was found and why, and is
//! accepted, discarded or put off. Nothing happens by itself. A
//! button searches at once.

use super::Visit;
use super::files::{LINE_ICON, item_icon};
use super::look::Look;
use crate::current::take_up;
use crate::dates::{long_day, today};
use crate::editor::parts::{Choice, MonthPicker};
use crate::keeper::keeper;
use crate::model::{Aim, Board, ChangeId, Ground, Kinship, ProjectId, Reply, Subject, SuggestedItem, Suggestion};
use crate::prefs::PREFS;
use crate::scout::{self, Search};
use filemar_fs::day::Day;
use filemar_i18n::{t, tf, tn, tr_mark};
use filemar_view::view_host::ViewHost;
use gpui::{
    AnyElement, App, Context, Div, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::rc::Rc;

/// A message the user wants to see again later; they choose when.
struct PuttingOff {
    aim: Aim,
    /// The month to pick a day from, once they want to; a day of it.
    month: Option<Day>,
}

/// What was accepted last, for the user to read.
struct Accepted {
    project: ProjectId,
    text: SharedString,
}

pub(super) struct Suggestions {
    host: &'static dyn ViewHost,
    look: Look,
    putting_off: Option<PuttingOff>,
    accepted: Option<Accepted>,
}

/// Where the user wants to go from here.
impl EventEmitter<Visit> for Suggestions {}

fn kinship_text(kinship: Kinship) -> &'static str {
    t(match kinship {
        Kinship::Name => tr_mark!("office.kin_name"),
        Kinship::Version => tr_mark!("office.kin_version"),
        Kinship::Neighbor => tr_mark!("office.kin_neighbor"),
    })
}

/// Why something is suggested.
fn reason(suggestion: &Suggestion) -> String {
    let day = Day::of_time(suggestion.changed).map(long_day).unwrap_or_default();
    match &suggestion.aim {
        Aim::NewProject { ground: Ground::Root(mark), .. } => tf!("office.suggest_root", mark.name(), day),
        Aim::NewProject { ground: Ground::AmongWork, .. } => tf!("office.suggest_among_work", day),
        Aim::NewProject { ground: Ground::Group, .. } => tf!("office.suggest_group", day),
        Aim::Files(_) => tf!("office.suggest_kin", day),
    }
}

impl Suggestions {
    pub(super) fn new(host: &'static dyn ViewHost) -> Suggestions {
        Suggestions { host, look: Look::Light, putting_off: None, accepted: None }
    }

    pub(super) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        cx.notify();
    }

    /// The user comes back to the page: what was accepted before is no news any more.
    pub(super) fn open(&mut self) {
        self.accepted = None;
        self.putting_off = None;
    }

    fn accept(&mut self, suggestion: &Suggestion, cx: &mut Context<Self>) {
        let case = self.host.path_case();
        let mut project = None;
        keeper(cx).change(ChangeId::new(), &mut |office| project = office.accept(suggestion, case), cx);
        self.putting_off = None;
        self.accepted = project.map(|project| {
            let text = match &suggestion.aim {
                Aim::NewProject { name, .. } => tf!("office.suggest_made", name),
                Aim::Files(_) => tn!("office.pc_clipped", suggestion.items.len()),
            };
            Accepted { project, text: text.into() }
        });
        cx.notify();
    }

    fn answer(&mut self, subjects: &[Subject], reply: Reply, cx: &mut Context<Self>) {
        let case = self.host.path_case();
        keeper(cx).change(ChangeId::new(), &mut |office| office.answer(subjects.to_vec(), reply, case), cx);
        self.putting_off = None;
        self.accepted = None;
        cx.notify();
    }

    fn head(&self, cx: &mut Context<Self>) -> Div {
        let colors = self.look.colors();
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(34.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(colors.line);
        let search = match scout::search(self.host, cx) {
            Search::Runs => {
                div().flex_none().text_color(colors.inks.soft).child(t("office.search_runs")).into_any_element()
            }
            Search::Off | Search::Awaited | Search::Done(_) => {
                let host = self.host;
                let search = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| scout::search_now(host, cx);
                let button =
                    colors.inks.text_button("search-now", None, t("office.search_now"), Choice::Chosen, search);
                button.h(px(24.0)).flex_none().into_any_element()
            }
        };
        let title = |text: SharedString| div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(text);
        // An accepted project may be taken back or thrown away meanwhile.
        let head =
            match self.accepted.as_ref().filter(|accepted| keeper(cx).office(cx).project(accepted.project).is_some()) {
                Some(Accepted { project, text }) => {
                    let project = *project;
                    let show = cx.listener(move |_: &mut Self, _, _, cx| {
                        take_up(Board::Project(project), cx);
                        cx.emit(Visit::Files);
                    });
                    let show =
                        colors.inks.text_button("show-project", None, t("office.suggest_show"), Choice::Chosen, show);
                    head.child(title(text.clone())).child(show.h(px(24.0)))
                }
                None => head.child(title(t("office.pc_suggestions").into())),
            };
        head.child(div().flex_1()).child(search)
    }

    fn heading(suggestion: &Suggestion, cx: &App) -> String {
        match &suggestion.aim {
            Aim::NewProject { name, .. } => tf!("office.suggest_project", name),
            Aim::Files(project) => {
                let name = keeper(cx).office(cx).project(*project).map(|p| p.name.to_string()).unwrap_or_default();
                let count = suggestion.items.len();
                tn!("office.suggest_files", count, count, name)
            }
        }
    }

    /// A file or folder of a message: a click shows where it lies. One that seems to belong to a project can be
    /// discarded alone.
    fn item(&self, id: (usize, usize), item: &SuggestedItem, aim: &Aim, cx: &mut Context<Self>) -> AnyElement {
        const ROW: f32 = 23.0;
        let colors = self.look.colors();
        let (message, row) = id;
        let id = message * MOST_ROWS + row;
        let path = item.path.clone();
        let show = cx.listener(move |_: &mut Self, _, _, cx| cx.emit(Visit::Place(path.clone())));
        let name = item.path.name().map_or_else(|| item.path.to_string(), std::borrow::Cow::into_owned);
        let folder = item.path.parent().map(|folder| folder.to_string()).unwrap_or_default();
        let remark = |text: SharedString| {
            div().min_w_0().truncate().text_size(px(11.5)).text_color(colors.inks.soft).child(text)
        };
        let place = colors
            .inks
            .button(("item", id), Choice::Open, show)
            .flex_1()
            .min_w_0()
            .h(px(ROW))
            .px(px(5.0))
            .gap(px(8.0))
            .justify_start()
            .child(item_icon(item.kind, LINE_ICON, colors))
            .child(div().flex_none().max_w(px(300.0)).truncate().child(name))
            .children(item.kinship.map(|kinship| remark(kinship_text(kinship).into()).flex_none()))
            .child(remark(folder.into()));
        let leave_out = match aim {
            Aim::Files(project) => {
                let subjects = [Subject::Kin { project: *project, item: item.path.clone() }];
                let discard = cx.listener(move |this: &mut Self, _, _, cx| this.answer(&subjects, Reply::Never, cx));
                Some(colors.inks.button(("leave-out", id), Choice::Open, discard).size(px(ROW)).child("✕"))
            }
            Aim::NewProject { .. } => None,
        };
        div().flex().items_center().child(place).children(leave_out).into_any_element()
    }

    /// The days on which a message may come back.
    fn when(&self, index: usize, month: Option<Day>, subjects: &Rc<[Subject]>, cx: &mut Context<Self>) -> Div {
        const WEEK: i32 = 7;
        const PICKER_WIDTH: f32 = 230.0;
        let inks = self.look.colors().inks;
        let today = today();
        let on = |id: &'static str, label: &'static str, day: Day| {
            let subjects = subjects.clone();
            let put_off = cx.listener(move |this: &mut Self, _, _, cx| this.answer(&subjects, Reply::Later(day), cx));
            inks.text_button((id, index), None, label, Choice::Open, put_off).h(px(25.0))
        };
        let tomorrow = on("tomorrow", t("office.later_tomorrow"), today.plus(1));
        let week = on("in-a-week", t("office.later_week"), today.plus(WEEK));
        let pick = cx.listener(move |this: &mut Self, _, _, cx| {
            if let Some(putting_off) = &mut this.putting_off {
                putting_off.month = match putting_off.month {
                    Some(_) => None,
                    None => Some(today),
                };
            }
            cx.notify();
        });
        let date =
            inks.text_button(("on-a-day", index), None, t("office.later_date"), Choice::of(month.is_some()), pick);
        let row = div().flex().gap(px(2.0)).child(tomorrow).child(week).child(date.h(px(25.0)));
        let picker = month.map(|month| {
            let (this, subjects) = (cx.entity(), subjects.clone());
            // A day that is over would bring it back at once.
            let pick = Rc::new(move |day: Option<Day>, _: &mut Window, cx: &mut App| {
                if let Some(day) = day.filter(|day| *day > today) {
                    this.update(cx, |this, cx| this.answer(&subjects, Reply::Later(day), cx));
                }
            });
            let this = cx.entity();
            let turn = Rc::new(move |month: Day, _: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    if let Some(putting_off) = &mut this.putting_off {
                        putting_off.month = Some(month);
                    }
                    cx.notify();
                });
            });
            let prefs = PREFS.get(self.host.view_sections(cx));
            const DAY_HEIGHT: f32 = 24.0;
            let picker = MonthPicker {
                month,
                picked: None,
                hours: &prefs.hours,
                inks,
                cell: DAY_HEIGHT,
                none: "".into(),
                pick,
                turn,
            };
            div().w(px(PICKER_WIDTH)).child(picker.element())
        });
        div().flex().flex_col().gap(px(4.0)).child(row).children(picker)
    }

    fn message(&self, index: usize, suggestion: &Suggestion, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.look.colors();
        let inks = colors.inks;
        let subjects: Rc<[Subject]> = suggestion.subjects().into();
        let putting_off = self.putting_off.as_ref().filter(|putting_off| putting_off.aim == suggestion.aim);
        let accepted = suggestion.clone();
        let accept = cx.listener(move |this: &mut Self, _, _, cx| this.accept(&accepted, cx));
        let (aim, is_open) = (suggestion.aim.clone(), putting_off.is_some());
        let later = cx.listener(move |this: &mut Self, _, _, cx| {
            this.putting_off = (!is_open).then(|| PuttingOff { aim: aim.clone(), month: None });
            cx.notify();
        });
        let discarded = subjects.clone();
        let discard = cx.listener(move |this: &mut Self, _, _, cx| this.answer(&discarded, Reply::Never, cx));
        let buttons = div()
            .flex()
            .gap(px(4.0))
            .child(
                inks.text_button(("accept", index), None, t("office.suggest_accept"), Choice::Chosen, accept)
                    .h(px(25.0)),
            )
            .child(
                inks.text_button(("later", index), None, t("office.suggest_later"), Choice::of(is_open), later)
                    .h(px(25.0)),
            )
            .child(
                inks.text_button(("discard", index), None, t("office.suggest_discard"), Choice::Open, discard)
                    .h(px(25.0)),
            );
        let shown = suggestion.items.iter().take(MOST_ROWS).enumerate();
        let items: Vec<AnyElement> =
            shown.map(|(row, item)| self.item((index, row), item, &suggestion.aim, cx)).collect();
        let more = suggestion.items.len().saturating_sub(MOST_ROWS);
        let more = (more > 0).then(|| div().px(px(5.0)).text_color(inks.soft).child(tn!("office.suggest_more", more)));
        let when = putting_off.map(|putting_off| self.when(index, putting_off.month, &subjects, cx));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.0))
            .p(px(10.0))
            .rounded(px(5.0))
            .bg(colors.card)
            .border_1()
            .border_color(colors.card_edge)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(Self::heading(suggestion, cx)))
            .child(div().text_color(inks.soft).child(reason(suggestion)))
            .child(div().flex().flex_col().children(items).children(more))
            .child(buttons)
            .children(when)
            .into_any_element()
    }
}

/// At most this many files of a message are listed.
const MOST_ROWS: usize = 8;

impl Render for Suggestions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let suggestions = scout::suggestions(self.host, cx);
        let content = if suggestions.is_empty() {
            let text = match scout::search(self.host, cx) {
                Search::Off => t("office.suggest_off").to_owned(),
                Search::Awaited | Search::Runs => t("office.suggest_searching").to_owned(),
                Search::Done(lookback) => tn!("office.suggest_none", lookback.days()),
            };
            div().p(px(18.0)).text_color(self.look.colors().inks.soft).child(text)
        } else {
            let messages: Vec<AnyElement> =
                suggestions.iter().enumerate().map(|(index, s)| self.message(index, s, cx)).collect();
            div().flex().flex_col().gap(px(8.0)).p(px(10.0)).children(messages)
        };
        // Not a column itself: that would squeeze the messages instead of scrolling them.
        let list = div().id("suggestions").flex_1().min_h_0().overflow_y_scroll().child(content);
        div().size_full().flex().flex_col().child(self.head(cx)).child(list)
    }
}
