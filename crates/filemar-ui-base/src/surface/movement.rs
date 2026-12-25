//! How controls move while the interface floats: up under the pointer, down when pressed, and sideways with the
//! window's [`Lean`]. A control is moved where it is painted; where it is clicked stays where it lies at rest.

use super::lean::Lean;
use super::{Elevation, Role, State, Surface};
use crate::anim::{self, Anim};
use crate::theme::{self, Palette, metrics as m};
use filemar_core::settings::Floating;
use gpui::{
    App, Div, ElementPose, GlobalElementId, InteractiveElement, IntoElement, ParentElement as _, Pixels, Point,
    PointerContact, StyleRefinement, Styled, Window, div, point, px,
};

/// The strengths of a floating material that its movement follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movement {
    /// The height of everything, 1 for the usual one.
    height: f32,
    /// The strength of the parallax, 1 for the usual one.
    parallax: f32,
}

impl Movement {
    /// The share of a change in height by which a control moves up.
    const CLIMB: f32 = 0.9;
    /// The most a control moves up or down in points: beyond, it would leave its bar.
    const MAX_CLIMB: f32 = 2.0;
    /// The most a control sways in points, for the same reason.
    const MAX_SWAY: f32 = 7.5;
    /// The room a control needs around it to move: all of the climb and of the sway.
    const ROOM: f32 = Self::MAX_CLIMB + Self::MAX_SWAY * Lean::FULL;
    /// The points the ground sways against the controls above it.
    const GROUND_SWAY: f32 = -5.0;

    pub(super) fn of(floating: Floating) -> Movement {
        Movement { height: floating.height.factor(), parallax: floating.parallax.factor() }
    }

    /// Whether anything shifts with the pointer.
    pub(super) fn sways(self) -> bool {
        self.parallax > 0.0
    }

    /// How many points a control of `role` lies higher in `state` than at rest.
    fn climb(self, role: Role, state: State) -> f32 {
        if role.keeps_place() {
            return 0.0;
        }
        let height = |state: State| role.elevation(state).points(self.height);
        ((height(state) - height(State::Rest)) * Self::CLIMB).clamp(-Self::MAX_CLIMB, Self::MAX_CLIMB)
    }

    /// How many points a control of `role` sways.
    fn sway(self, role: Role) -> f32 {
        role.depth().map_or(0.0, |depth| self.sway_at(depth))
    }

    fn sway_at(self, depth: Elevation) -> f32 {
        (depth.points(self.height) * self.parallax).min(Self::MAX_SWAY)
    }

    fn ground_sway(self) -> f32 {
        Self::GROUND_SWAY * self.parallax
    }

    /// Whether anything in `window` lies elsewhere at the lean `b` than at `a`.
    pub(super) fn shifts_between(self, a: Lean, b: Lean, window: &Window) -> bool {
        [self.sway_at(Elevation::CONTROL), self.ground_sway()]
            .into_iter()
            .any(|sway| a.shift(sway, window) != b.shift(sway, window))
    }

    /// The room the ground needs beyond the window's edges, so that none shows when it sways.
    fn ground_room(self) -> Pixels {
        px((self.ground_sway().abs() * Lean::FULL).ceil() + 1.0)
    }
}

/// A box that cuts off the `controls` in it where they no longer fit, but leaves them room to move. It takes the
/// space of the controls alone.
pub fn clipped(controls: impl IntoElement) -> Div {
    let room = px(Movement::ROOM);
    div().flex().min_w_0().overflow_hidden().m(-room).p(room).child(controls)
}

/// `ground`, a face that fills the window, swaying with the pointer below everything else.
pub fn sway_ground<S: Styled>(ground: S, p: &Palette, window: &Window, cx: &App) -> S {
    let Some(movement) = p.material.movement() else { return ground.inset_0() };
    let (room, shift) = (movement.ground_room(), Lean::of(window, cx).shift(movement.ground_sway(), window));
    ground.left(shift.x - room).right(-shift.x - room).top(shift.y - room).bottom(-shift.y - room)
}

/// The states a control goes through under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// None: it does not answer the pointer.
    Still,
    Hover,
    HoverAndPress,
}

impl Answer {
    fn state(self, contact: PointerContact) -> State {
        match (self, contact) {
            (Answer::Still, _) | (_, PointerContact::Away) => State::Rest,
            (Answer::HoverAndPress, PointerContact::Pressed) => State::Pressed,
            (Answer::Hover, PointerContact::Pressed) | (_, PointerContact::Over) => State::Hovered,
        }
    }
}

/// What a control goes over from and to when its state or its role changes. Kept with the element between frames.
struct Transition {
    from: Stance,
    /// Where it was headed in the last frame.
    to: Stance,
    role: Role,
    state: State,
    /// 0 at `from`, 1 arrived.
    way: Anim,
}

impl Transition {
    /// The stance at `now`.
    fn stance(&self, now: f64, duration: f32) -> Stance {
        if !self.way.is_moving(now, duration) {
            return self.to.clone();
        }
        let t = self.way.get(now, duration);
        Stance {
            surface: Surface::between(&self.from.surface, &self.to.surface, t),
            climb: self.from.climb + (self.to.climb - self.from.climb) * t,
        }
    }
}

/// The look of a control and how far it has climbed.
#[derive(Clone)]
struct Stance {
    surface: Surface,
    climb: f32,
}

/// `element`, a control of `role` in its look at rest, moving as `movement` says.
pub(super) fn moving<E: InteractiveElement>(
    element: E,
    movement: Movement,
    role: Role,
    answer: Answer,
    p: &Palette,
) -> E {
    let sway = movement.sway(role);
    if answer == Answer::Still && sway == 0.0 {
        return element;
    }
    let stance = |state| Stance { surface: p.surface(role, state), climb: movement.climb(role, state) };
    let stances = [State::Rest, State::Hovered, State::Pressed].map(|state| (state, stance(state)));
    element.posed(move |contact, id, window, cx| {
        let still = theme::settings(cx).is_none_or(anim::transitions_off);
        let state = answer.state(contact);
        let [(_, rest), ..] = &stances;
        let target = stances.iter().find(|(s, _)| *s == state).map_or(rest, |(_, stance)| stance);
        if still {
            return ElementPose { style: worn(state, &target.surface), offset: Point::default() };
        }
        let sideways = Lean::of(window, cx).shift(sway, window);
        let (climb, style) = match id.filter(|_| answer != Answer::Still) {
            Some(id) => go_over(id, role, state, target, window, cx),
            None => (target.climb, worn(state, &target.surface)),
        };
        ElementPose { style, offset: sideways + window.pixel_snap_point(point(px(0.0), px(-climb))) }
    })
}

/// The style of a control resting in `state`: at rest it already wears its look.
fn worn(state: State, surface: &Surface) -> StyleRefinement {
    match state {
        State::Rest | State::Unavailable => StyleRefinement::default(),
        State::Hovered | State::Pressed => surface.clone().tint(StyleRefinement::default()),
    }
}

/// Where the element `id` is on its way to `target`; asks for the next frame until it has arrived.
fn go_over(
    id: &GlobalElementId,
    role: Role,
    state: State,
    target: &Stance,
    window: &mut Window,
    cx: &mut App,
) -> (f32, StyleRefinement) {
    let (now, duration) = (anim::now(), m::MOTION_MOVE.as_secs_f32());
    let on_the_way = window.with_element_state(id, |kept: Option<Transition>, _| {
        let mut transition = kept.unwrap_or_else(|| Transition {
            from: target.clone(),
            to: target.clone(),
            role,
            state,
            way: Anim::new(1.0),
        });
        if (transition.role, transition.state) != (role, state) {
            let from = transition.stance(now, duration);
            let mut way = Anim::new(0.0);
            way.set(1.0, now, duration);
            transition = Transition { from, to: target.clone(), role, state, way };
        } else {
            // The look of a state changes with the theme and while the interface rises.
            transition.to = target.clone();
        }
        let shown = transition.way.is_moving(now, duration).then(|| transition.stance(now, duration));
        (shown, transition)
    });
    match on_the_way {
        Some(stance) => {
            anim::request_frame(window, cx);
            (stance.climb, stance.surface.tint(StyleRefinement::default()))
        }
        None => (target.climb, worn(state, &target.surface)),
    }
}
