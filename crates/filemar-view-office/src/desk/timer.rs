//! The kitchen timer: how its upper half is turned ([`Dial`]), the hand that turns it ([`Grip`]), and the card beside
//! it that says what it runs for and how long still, on which the user, close to it, chooses that.

use super::{Reach, seen_from};
use crate::badge::Badge;
use crate::board::held_paper;
use crate::board::paper::{INK, PAPER, RED, SOFT_INK};
use crate::clockwork;
use crate::current::{badge, current, take_up};
use crate::dates::today;
use crate::editor::parts::{Choice, button, button_over};
use crate::keeper::keeper;
use crate::model::{Board, Office, Paging, Pomodoro, Stretch, TimerLength};
use crate::wording::{length_text, stretch_name, stretch_over};
use filemar_i18n::tf;
use filemar_ui_base::color::{RgbaExt as _, hex_alpha};
use filemar_ui_base::geom::{V2, v2};
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{Object, Ray, Sheet};
use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, Rgba, Styled as _,
    div, px,
};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::{Duration, Instant};

/// Its radius at the seam.
const RADIUS: f32 = 0.0465;
/// How far (radians) a minute is on its scale.
const MINUTE: f32 = TAU / TimerLength::LONGEST as f32;

/// The card's size in meters and the pixels it is laid out in.
const CARD: V2 = v2(0.13, 0.078);
pub(super) const CARD_PIXELS: V2 = v2(400.0, 240.0);

/// How the upper half is turned, in steps small enough to look smooth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dial(u16);

impl Dial {
    /// The seconds of a step.
    const STEP: Duration = Duration::from_secs(10);

    pub(super) fn now(cx: &App) -> Dial {
        let left = clockwork::timer(cx).left(Instant::now());
        Dial((left.as_secs_f32() / Self::STEP.as_secs_f32()).round() as u16)
    }

    /// Brings the minutes that are left over the mark on the lower half. They grow to the right.
    pub(crate) fn turn(self) -> Quat {
        const STEPS_PER_MINUTE: f32 = 6.0;
        Quat::from_rotation_y(-MINUTE * f32::from(self.0) / STEPS_PER_MINUTE)
    }
}

/// The user turns the upper half.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grip {
    /// Where it was taken, to the right of the timer's middle in meters.
    at: f32,
    /// The minutes it showed then.
    minutes: f32,
}

impl Grip {
    /// Takes it where `sight` meets the front of the timer that stands at `timer`.
    pub(crate) fn at(sight: Ray, timer: Affine3A, cx: &App) -> Option<Grip> {
        const SECONDS: f32 = 60.0;
        let minutes = clockwork::timer(cx).left(Instant::now()).as_secs_f32() / SECONDS;
        Some(Grip { at: beside(sight, timer)?, minutes })
    }

    /// What it shows once the hand is where `sight` goes: pulled to the left, it is wound up.
    pub(crate) fn turned(self, sight: Ray, timer: Affine3A) -> Option<TimerLength> {
        let way = self.at - beside(sight, timer)?;
        Some(TimerLength::nearest(self.minutes + way / RADIUS / MINUTE))
    }
}

/// How far to the right of the timer's middle `sight` passes its front.
fn beside(sight: Ray, timer: Affine3A) -> Option<f32> {
    // The viewer may stand on any side of it.
    let sight = seen_from(sight, Affine3A::from_translation(timer.translation.into()));
    let far = (RADIUS - sight.origin.z) / sight.direction.z;
    (far > 0.0 && far.is_finite()).then_some(sight.origin.x + sight.direction.x * far)
}

/// Takes up what comes before or after the current project.
pub(crate) fn take_up_neighbor(paging: Paging, cx: &mut App) {
    let to = neighbor(current(cx), &choices(keeper(cx).office(cx)), paging);
    take_up(to, cx);
}

/// What comes before or after `board`, around the ends.
fn neighbor(board: Board, choices: &[Board], paging: Paging) -> Board {
    let at = choices.iter().position(|other| *other == board).unwrap_or(0);
    let to = match paging {
        Paging::Back => at + choices.len() - 1,
        Paging::On => at + 1,
    };
    choices[to % choices.len()]
}

/// The card, which stands beside the timer at `timer`.
pub(super) fn card(sheet: Sheet, timer: Affine3A) -> Object {
    /// The middle of its lower edge as seen from the timer, and how far (radians) it leans back.
    const FOOT: Vec3 = Vec3::new(-0.13, 0.001, 0.045);
    const LEAN: f32 = 0.92;
    let placement = timer
        * Affine3A::from_translation(FOOT)
        * Affine3A::from_rotation_x(LEAN - FRAC_PI_2)
        * Affine3A::from_translation(Vec3::Y * CARD.y / 2.0);
    held_paper(sheet, CARD, placement)
}

/// What can be worked on: what belongs to no project, then the projects that are not done.
fn choices(office: &Office) -> Vec<Board> {
    let projects = office.projects_by_rank().into_iter().filter(|project| !project.status.is_done());
    std::iter::once(Board::General).chain(projects.map(|project| Board::Project(project.id()))).collect()
}

/// The minutes and seconds the timer has left.
fn time_left(timer: &Pomodoro) -> String {
    const MINUTE: u64 = 60;
    // Rounded up, so that a timer just started shows its whole time.
    let left = timer.left(Instant::now()).as_millis().div_ceil(1000) as u64;
    format!("{:02}:{:02}", left / MINUTE, left % MINUTE)
}

/// `name`, that of what the timer runs for, with the time worked on it today if it is a project.
fn name_with_time(name: String, timer: &Pomodoro, office: &Office) -> String {
    let Some(project) = timer.serves().project().and_then(|id| office.project(id)) else { return name };
    let unwritten = timer.unwritten(Instant::now()).map_or(Duration::ZERO, |(_, time)| time);
    format!("{name} · {}", length_text(project.times.total_on(today()) + unwritten))
}

pub(super) fn card_element(reach: Reach, cx: &App) -> AnyElement {
    let (timer, office, badge) = (clockwork::timer(cx), keeper(cx).office(cx), badge(cx));
    let card = div().size_full().flex().flex_col().bg(PAPER).text_color(INK);
    let body = div().flex_1().min_h_0().flex().flex_col();
    match reach {
        Reach::Far => {
            let line = |text: String| div().max_w_full().truncate().text_size(px(30.0)).child(text);
            let head = match timer.rang() {
                Some(ended) => line(stretch_over(ended).to_owned()).text_color(RED).font_weight(FontWeight::SEMIBOLD),
                None if timer.is_held() => {
                    line(tf!("office.interrupted", stretch_name(timer.stretch()))).text_color(SOFT_INK)
                }
                None => line(stretch_name(timer.stretch()).to_owned()).text_color(SOFT_INK),
            };
            let left = div().text_size(px(84.0)).line_height(px(92.0)).font_weight(FontWeight::SEMIBOLD);
            let name = name_with_time(badge.name, timer, office);
            let foot = foot(badge.color).justify_center().px(px(12.0)).text_size(px(30.0));
            let body = body.px(px(16.0)).justify_center().items_center().gap(px(4.0));
            card.child(body.child(head).child(left.child(time_left(timer))))
                .child(foot.child(div().min_w_0().truncate().child(name)))
                .into_any_element()
        }
        Reach::Close => {
            let rows = Stretch::ALL.into_iter().enumerate().map(|(index, stretch)| stretch_row(index, stretch, timer));
            card.occlude()
                .text_size(px(19.0))
                .child(body.p(px(14.0)).gap(px(4.0)).justify_center().children(rows))
                .child(choice_row(badge, timer.serves(), office))
                .into_any_element()
        }
    }
}

/// The lower part of the card, in the `color` of the current project.
fn foot(color: Rgba) -> Div {
    const HEIGHT: f32 = 58.0;
    let foot = div().flex().flex_none().items_center().h(px(HEIGHT)).bg(color);
    foot.text_color(color.text_on()).font_weight(FontWeight::SEMIBOLD)
}

/// A kind of stretch with its length; the one with work also says how many rounds are done.
fn stretch_row(index: usize, stretch: Stretch, timer: &Pomodoro) -> AnyElement {
    const DOT: f32 = 11.0;
    let minutes = tf!("office.minutes", timer.rhythm().length(stretch).minutes());
    let rounds = match stretch {
        Stretch::Work => timer.rhythm().rounds.count(),
        Stretch::ShortBreak | Stretch::LongBreak => 0,
    };
    let dots = (0..rounds).map(|round| {
        let dot = div().size(px(DOT)).rounded_full().border_2().border_color(RED);
        if round < timer.rounds_worked() { dot.bg(RED) } else { dot }
    });
    let choose = move |_: &_, _: &mut _, cx: &mut App| clockwork::choose(stretch, cx);
    button(("stretch", index), Choice::of(timer.stretch() == stretch), choose)
        .justify_start()
        .h(px(38.0))
        .px(px(10.0))
        .gap(px(6.0))
        .child(stretch_name(stretch))
        .children(dots)
        .child(div().flex_1())
        .child(div().text_color(SOFT_INK).child(minutes))
        .into_any_element()
}

/// What the work is for, between buttons to what comes before and after.
fn choice_row(badge: Badge, board: Board, office: &Office) -> Div {
    const HOVER: Rgba = hex_alpha(0xFFFFFF, 0.25);
    let choices = choices(office);
    let step = |id: &'static str, text: &'static str, paging: Paging| {
        let to = neighbor(board, &choices, paging);
        let step = button_over(id, HOVER, move |_, _, cx| take_up(to, cx));
        step.h(px(44.0)).w(px(44.0)).text_size(px(30.0)).child(text)
    };
    let name = div().flex_1().min_w_0().flex().justify_center().child(div().truncate().child(badge.name));
    foot(badge.color).px(px(8.0)).child(step("choice-back", "‹", Paging::Back)).child(name).child(step(
        "choice-on",
        "›",
        Paging::On,
    ))
}
