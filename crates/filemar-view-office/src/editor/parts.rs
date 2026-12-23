//! What the sheets to write on are built from: symbols drawn with a pen, buttons on paper and the month to pick a day
//! from.

use crate::board::paper::{INK, RED, SOFT_INK, WHITE};
use crate::dates::{day_of_month, long_day, month_and_year, weekday_short};
use crate::model::{Status, WorkingHours};
use filemar_fs::day::{Day, WEEKDAYS};
use filemar_ui_base::color::{RgbaExt as _, hex, hex_alpha};
use filemar_ui_base::pen::{Pen, icon};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Rgba,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::f32::consts::{FRAC_PI_2, PI};
use std::rc::Rc;

/// The colors of what is read and clicked on a ground, made for that ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Inks {
    pub(crate) ink: Rgba,
    /// For what matters less.
    pub(crate) soft: Rgba,
    /// For a day the user does not work on.
    pub(crate) free: Rgba,
    pub(crate) today: Rgba,
    /// The ground of a button under the pointer, and of one that is chosen.
    pub(crate) hover: Rgba,
    pub(crate) chosen: Rgba,
    /// What is read on the ground of one that is chosen.
    pub(crate) on_chosen: Rgba,
}

/// Those for the sheets of paper.
pub(crate) const PAPER: Inks = Inks {
    ink: INK,
    soft: SOFT_INK,
    free: RED,
    today: RED,
    hover: hex_alpha(0x000000, 0.06),
    chosen: hex_alpha(0x000000, 0.13),
    on_chosen: INK,
};

/// The ground beside the white paper, where symbols and choices are.
pub(super) const SIDE: Rgba = hex(0xE9E9EC);
/// The ruled lines, and the edges of buttons.
pub(super) const RULE: Rgba = hex(0xC9C9CF);
const EDGE: Rgba = hex(0xB9B9C0);
/// The line under a field that is written in.
pub(super) const WRITTEN_RULE: Rgba = hex(0x1565D8);
/// The usual size of a symbol.
pub(crate) const SYMBOL: f32 = 20.0;
/// The size of the letters on buttons.
pub(super) const BUTTON_TEXT: f32 = 14.0;

/// A small drawing that stands for something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Symbol {
    Status(Status),
    Day,
    Time,
    Due,
    Reminder,
    Recurrence,
    Project,
    Tasks,
    Favorite,
    /// A star that is not given.
    NoFavorite,
    Bin,
}

/// Points of an arc around the origin, clockwise from `from` to `to` (radians).
fn arc(radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 14;
    (0..=STEPS)
        .map(|i| from + (to - from) * i as f32 / STEPS as f32)
        .map(|angle| (radius * angle.cos(), radius * angle.sin()))
        .collect()
}

impl Symbol {
    fn draw(self, p: &mut Pen<'_>) {
        const ROUND: f32 = 6.5;
        match self {
            Symbol::Status(Status::None) => {
                const DASHES: usize = 8;
                for dash in 0..DASHES {
                    let from = dash as f32 * 2.0 * PI / DASHES as f32;
                    p.polyline(&arc(ROUND, from, from + PI / DASHES as f32));
                }
            }
            Symbol::Status(Status::Planned) => p.circle(0.0, 0.0, ROUND),
            Symbol::Status(Status::InProgress) => {
                p.circle(0.0, 0.0, ROUND);
                p.fill(&arc(ROUND, -FRAC_PI_2, FRAC_PI_2));
            }
            Symbol::Status(Status::Waiting) => {
                p.circle(0.0, 0.0, ROUND);
                p.polyline(&[(0.0, -4.0), (0.0, 0.0), (3.0, 2.0)]);
            }
            Symbol::Status(Status::Paused { .. }) => {
                p.fill_rect(-2.5, 0.0, 2.0, 11.0);
                p.fill_rect(2.5, 0.0, 2.0, 11.0);
            }
            Symbol::Status(Status::Done) => p.polyline(&[(-6.0, 0.5), (-1.8, 5.0), (6.0, -5.0)]),
            Symbol::Day => {
                p.rect(0.0, 1.0, 13.0, 11.0);
                p.line((-6.5, -1.5), (6.5, -1.5));
                p.line((-3.0, -7.0), (-3.0, -3.5));
                p.line((3.0, -7.0), (3.0, -3.5));
            }
            Symbol::Time => {
                p.circle(0.0, 0.0, ROUND);
                p.polyline(&[(0.0, -4.0), (0.0, 0.0), (3.0, 0.0)]);
            }
            Symbol::Due => {
                p.line((-5.0, 7.0), (-5.0, -7.0));
                p.polyline(&[(-5.0, -6.5), (5.5, -6.5), (2.5, -3.0), (5.5, 0.5), (-5.0, 0.5)]);
            }
            Symbol::Reminder => {
                let mut bell = vec![(-6.5, 4.5), (-4.5, 2.0), (-4.5, -1.5)];
                bell.extend(arc(4.5, PI, 2.0 * PI).into_iter().map(|(x, y)| (x, y - 1.5)));
                bell.extend([(4.5, 2.0), (6.5, 4.5)]);
                p.outline(&bell);
                p.line((-1.5, 6.8), (1.5, 6.8));
            }
            Symbol::Recurrence => {
                p.polyline(&arc(ROUND, 0.4, PI - 0.2));
                p.polyline(&arc(ROUND, PI + 0.4, 2.0 * PI - 0.2));
                p.polyline(&[(-6.5, 5.0), (-6.4, 1.3), (-3.0, 2.6)]);
                p.polyline(&[(6.5, -5.0), (6.4, -1.3), (3.0, -2.6)]);
            }
            Symbol::Project => {
                p.outline(&[(-6.5, 5.5), (-6.5, -5.5), (-1.5, -5.5), (0.5, -3.5), (6.5, -3.5), (6.5, 5.5)]);
            }
            Symbol::Tasks => {
                p.polyline(&[(-7.0, -5.0), (-5.7, -3.7), (-3.5, -6.0)]);
                p.polyline(&[(-7.0, 0.5), (-5.7, 1.8), (-3.5, -0.5)]);
                p.line((-6.5, 6.0), (-4.0, 6.0));
                for y in [-5.0, 0.5, 6.0] {
                    p.line((-1.0, y), (7.0, y));
                }
            }
            Symbol::Favorite | Symbol::NoFavorite => {
                const TIPS: usize = 5;
                const NOTCH: f32 = 0.45;
                let corner = |index: usize| {
                    let angle = index as f32 * PI / TIPS as f32 - FRAC_PI_2;
                    let far = if index.is_multiple_of(2) { ROUND } else { ROUND * NOTCH };
                    (far * angle.cos(), far * angle.sin())
                };
                let star: Vec<_> = (0..2 * TIPS).map(corner).collect();
                if self == Symbol::Favorite { p.fill(&star) } else { p.outline(&star) }
            }
            Symbol::Bin => {
                p.line((-6.5, -4.0), (6.5, -4.0));
                p.polyline(&[(-2.5, -4.0), (-2.5, -6.5), (2.5, -6.5), (2.5, -4.0)]);
                p.polyline(&[(-5.0, -4.0), (-4.0, 7.0), (4.0, 7.0), (5.0, -4.0)]);
            }
        }
    }

    pub(crate) fn element(self, color: Rgba) -> impl IntoElement {
        icon(SYMBOL, color, move |p| self.draw(p))
    }

    /// In another `size`, with the bold lines that suit the large letters on a sheet.
    pub(super) fn sized(self, size: f32, color: Rgba) -> impl IntoElement {
        const LINE: f32 = 1.75;
        icon(size, color, move |p| {
            p.set_width(LINE);
            p.set_scale(size / SYMBOL);
            self.draw(p);
        })
    }
}

/// Whether what a button stands for is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Chosen,
    Open,
}

impl Choice {
    pub(crate) fn of(chosen: bool) -> Choice {
        if chosen { Choice::Chosen } else { Choice::Open }
    }

    /// What is written on a button that is filled with `accent` when it is chosen.
    pub(super) fn ink(self, accent: Rgba) -> Rgba {
        match self {
            Choice::Chosen => accent.text_on(),
            Choice::Open => INK,
        }
    }
}

/// Something that can be clicked, on a ground that changes to `hover` under the pointer.
pub(crate) fn button_over(
    id: impl Into<ElementId>,
    hover: Rgba,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(click)
}

impl Inks {
    /// A piece of the ground that can be clicked.
    pub(crate) fn button(
        self,
        id: impl Into<ElementId>,
        choice: Choice,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        match choice {
            Choice::Chosen => button_over(id, self.chosen, click).bg(self.chosen),
            Choice::Open => button_over(id, self.hover, click),
        }
    }

    /// A button with a text, and a symbol before it.
    pub(crate) fn text_button(
        self,
        id: impl Into<ElementId>,
        symbol: Option<Symbol>,
        text: impl Into<SharedString>,
        choice: Choice,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        self.button(id, choice, click)
            .px(px(8.0))
            .h(px(28.0))
            .gap(px(6.0))
            .children(symbol.map(|symbol| symbol.element(self.ink)))
            .child(text.into())
    }
}

/// A piece of the paper that can be clicked.
pub(crate) fn button(
    id: impl Into<ElementId>,
    choice: Choice,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    PAPER.button(id, choice, click)
}

/// A button on paper with a text, and a symbol before it.
pub(crate) fn text_button(
    id: impl Into<ElementId>,
    symbol: Option<Symbol>,
    text: impl Into<SharedString>,
    choice: Choice,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    PAPER.text_button(id, symbol, text, choice, click)
}

/// The ground and the ink of what is chosen on a sheet of the color `accent`.
pub(super) fn paper_with(accent: Rgba) -> Inks {
    Inks { chosen: accent, on_chosen: accent.text_on(), ..PAPER }
}

/// A button with an edge, to choose one of several; the chosen one is filled with `accent`. What it holds has the color
/// of [`Choice::ink`].
pub(super) fn choice_button(
    id: impl Into<ElementId>,
    choice: Choice,
    accent: Rgba,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    const HOVER: Rgba = hex(0xEFEFF1);
    let (ground, edge, hover) = match choice {
        Choice::Chosen => (accent, accent, accent),
        Choice::Open => (WHITE, EDGE, HOVER),
    };
    button_over(id, hover, click)
        .justify_start()
        .min_w_0()
        .h(px(40.0))
        .px(px(8.0))
        .gap(px(8.0))
        .border(px(1.5))
        .border_color(edge)
        .bg(ground)
        .text_color(choice.ink(accent))
        .text_size(px(BUTTON_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
}

/// A [`choice_button`] with a text, and a symbol before it.
pub(super) fn choice_text_button(
    id: impl Into<ElementId>,
    symbol: Option<Symbol>,
    text: impl Into<SharedString>,
    choice: Choice,
    accent: Rgba,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    choice_button(id, choice, accent, click)
        .children(symbol.map(|symbol| symbol.sized(SYMBOL, choice.ink(accent))))
        .child(div().min_w_0().truncate().child(text.into()))
}

/// What picking a day does; `None` is no day.
pub(crate) type PickDay = Rc<dyn Fn(Option<Day>, &mut Window, &mut App)>;

/// What showing another month does; the day is one of it.
pub(crate) type TurnMonth = Rc<dyn Fn(Day, &mut Window, &mut App)>;

/// A month to pick a day from.
pub(crate) struct MonthPicker<'a> {
    /// A day of the shown month.
    pub(crate) month: Day,
    pub(crate) picked: Option<Day>,
    pub(crate) hours: &'a WorkingHours,
    pub(crate) inks: Inks,
    /// How high a day is.
    pub(crate) cell: f32,
    /// The button for no day.
    pub(crate) none: SharedString,
    pub(crate) pick: PickDay,
    /// Shows the month with this day.
    pub(crate) turn: TurnMonth,
}

impl MonthPicker<'_> {
    pub(crate) fn element(self) -> impl IntoElement {
        let days = self.month.month();
        let first = self.hours.week_of(days.first()).first();
        let weeks = days.last().days_since(first) / WEEKDAYS as i32 + 1;
        let turn = |id: &'static str, text: &'static str, months: i32| {
            let (turn, to) = (self.turn.clone(), days.first().plus_months(months));
            self.inks.text_button(id, None, text, Choice::Open, move |_, window, cx| turn(to, window, cx))
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(turn("month-back", "‹", -1))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(month_and_year(days.first())))
            .child(turn("month-on", "›", 1));
        let names = (0..WEEKDAYS as i32).map(|d| {
            let name = weekday_short(first.plus(d).weekday());
            div().flex_1().flex().justify_center().text_size(px(11.0)).text_color(self.inks.soft).child(name)
        });
        let today = Day::today();
        let rows = (0..weeks).map(|week| {
            let cells = (0..WEEKDAYS as i32).map(|d| {
                let day = first.plus(week * WEEKDAYS as i32 + d);
                if !days.contains(day) {
                    return div().flex_1().into_any_element();
                }
                let pick = self.pick.clone();
                let color = match () {
                    () if self.picked == Some(day) => self.inks.on_chosen,
                    () if Some(day) == today => self.inks.today,
                    () if self.hours.works_on(day) => self.inks.ink,
                    () => self.inks.free,
                };
                let choice = Choice::of(self.picked == Some(day));
                let is_today = Some(day) == today;
                self.inks
                    .button(SharedString::from(long_day(day)), choice, move |_, window, cx| pick(Some(day), window, cx))
                    .flex_1()
                    .h(px(self.cell))
                    .when(is_today, |cell| cell.border_2().border_color(self.inks.today))
                    .text_color(color)
                    .child(day_of_month(day).to_string())
                    .into_any_element()
            });
            div().flex().children(cells)
        });
        let pick = self.pick.clone();
        let none = self.picked.map(|_| {
            self.inks.text_button("no-day", None, self.none, Choice::Open, move |_, window, cx| pick(None, window, cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(1.0))
            .child(head)
            .child(div().flex().children(names))
            .children(rows)
            .children(none)
    }
}
