//! The kitchen timer: how its upper half is turned ([`Dial`]), the hand that turns it ([`Grip`]), and the card beside
//! it that says what it runs for and how long still, on which the user, close to it, chooses that.

use super::{Reach, seen_from};
use crate::board::held_paper;
use crate::board::paper::{INK, PAPER, RED, SOFT_INK};
use crate::clockwork;
use crate::dates::today;
use crate::editor::parts::{Choice, button, text_button};
use crate::keeper::keeper;
use crate::model::{Office, Paging, Pomodoro, Purpose, Stretch, TimerLength};
use crate::wording::{length_text, stretch_name, stretch_over};
use filemar_i18n::{t, tf};
use filemar_ui_base::geom::{V2, v2};
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{Object, Ray, Sheet};
use gpui::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, div, px,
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

/// Chooses what the timer runs for: the purpose before or after the one it has.
pub(crate) fn serve_neighbor(paging: Paging, cx: &mut App) {
    let to = neighbor(clockwork::timer(cx).purpose(), &purposes(keeper(cx).office(cx)), paging);
    clockwork::serve(to, cx);
}

/// The purpose before or after `purpose`, around the ends.
fn neighbor(purpose: Purpose, purposes: &[Purpose], paging: Paging) -> Purpose {
    let at = purposes.iter().position(|other| *other == purpose).unwrap_or(0);
    let to = match paging {
        Paging::Back => at + purposes.len() - 1,
        Paging::On => at + 1,
    };
    purposes[to % purposes.len()]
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

/// The purposes to choose from: breaks alone, then the projects that are not done.
fn purposes(office: &Office) -> Vec<Purpose> {
    let projects = office.projects_by_rank().into_iter().filter(|project| !project.status.is_done());
    std::iter::once(Purpose::Breaks).chain(projects.map(|project| Purpose::Project(project.id()))).collect()
}

fn purpose_name(purpose: Purpose, office: &Office) -> String {
    let project = purpose.project().and_then(|id| office.project(id));
    project.map_or_else(|| t("office.without_project").to_owned(), |project| project.name.to_string())
}

/// The minutes and seconds the timer has left.
fn time_left(timer: &Pomodoro) -> String {
    const MINUTE: u64 = 60;
    // Rounded up, so that a timer just started shows its whole time.
    let left = timer.left(Instant::now()).as_millis().div_ceil(1000) as u64;
    format!("{:02}:{:02}", left / MINUTE, left % MINUTE)
}

/// What the timer runs for; for a project with the time worked on it today.
fn purpose_with_time(timer: &Pomodoro, office: &Office) -> String {
    let name = purpose_name(timer.purpose(), office);
    let Some(project) = timer.purpose().project().and_then(|id| office.project(id)) else { return name };
    let unwritten = timer.unwritten(Instant::now()).map_or(Duration::ZERO, |(_, time)| time);
    format!("{name} · {}", length_text(project.times.total_on(today()) + unwritten))
}

pub(super) fn card_element(reach: Reach, cx: &App) -> AnyElement {
    let (timer, office) = (clockwork::timer(cx), keeper(cx).office(cx));
    let ground = div().size_full().flex().flex_col().p(px(16.0)).bg(PAPER).text_color(INK);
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
            ground
                .justify_center()
                .items_center()
                .gap(px(4.0))
                .child(head)
                .child(left.child(time_left(timer)))
                .child(line(purpose_with_time(timer, office)).font_weight(FontWeight::SEMIBOLD))
                .into_any_element()
        }
        Reach::Close => ground
            .occlude()
            .gap(px(4.0))
            .text_size(px(19.0))
            .children(Stretch::ALL.into_iter().enumerate().map(|(index, stretch)| stretch_row(index, stretch, timer)))
            .child(div().flex_1())
            .child(purpose_row(timer.purpose(), office))
            .into_any_element(),
    }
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

/// What the work is for, between buttons to the one before and after.
fn purpose_row(purpose: Purpose, office: &Office) -> AnyElement {
    let purposes = purposes(office);
    let step = |id: &'static str, text: &'static str, paging: Paging| {
        let to = neighbor(purpose, &purposes, paging);
        text_button(id, None, text, Choice::Open, move |_, _, cx| clockwork::serve(to, cx))
            .h(px(40.0))
            .w(px(40.0))
            .text_size(px(28.0))
    };
    let name = div()
        .flex_1()
        .min_w_0()
        .flex()
        .justify_center()
        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(purpose_name(purpose, office)));
    div()
        .flex()
        .items_center()
        .child(step("purpose-back", "‹", Paging::Back))
        .child(name)
        .child(step("purpose-on", "›", Paging::On))
        .into_any_element()
}
