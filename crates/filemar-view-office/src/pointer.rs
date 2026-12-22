//! The mouse in the office ([`Pointer`]): where it is, a press that is a click or became looking around, and how long
//! it has rested at the picture's edge.

use crate::viewer::{Look, Turn};
use filemar_ui_base::geom::{Rect, V2};
use gpui::space::glam::Vec2;
use std::time::Duration;

/// Pointer travel (pixels) up to which a press is a click.
const CLICK_SLOP: f32 = 6.0;
/// How close (pixels) to the picture's edge the pointer turns the viewer.
const EDGE: f32 = 16.0;
/// How long it has to rest there.
const EDGE_REST: Duration = Duration::from_millis(260);

/// A press of the left button that was not let go yet.
#[derive(Clone, Copy)]
struct Press {
    at: V2,
    /// Where the viewer looked then.
    look: Look,
    /// Whether it moved on, so it is no click.
    drags: bool,
}

/// What a movement of the mouse means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Motion {
    /// The mouse just moves.
    Over,
    /// A press just became a drag that began here.
    DragBegins(V2),
    /// A drag goes on and makes the viewer look there.
    Drags(Look),
}

/// The pointer rests at an edge.
#[derive(Clone, Copy)]
struct Edge {
    turn: Turn,
    /// When it came there; `None` once the viewer turned for it.
    since: Option<f64>,
}

#[derive(Default)]
pub(crate) struct Pointer {
    /// Where the pointer is over the view (window coordinates).
    at: Option<V2>,
    press: Option<Press>,
    edge: Option<Edge>,
}

impl Pointer {
    pub(crate) fn at(&self) -> Option<V2> {
        self.at
    }

    pub(crate) fn drags(&self) -> bool {
        self.press.is_some_and(|press| press.drags)
    }

    pub(crate) fn press(&mut self, at: V2, look: Look) {
        self.at = Some(at);
        self.edge = None;
        self.press = Some(Press { at, look, drags: false });
    }

    /// The pointer moved to `at` over the view in `area`; returns what that means.
    pub(crate) fn moved(&mut self, at: V2, area: Rect, now: f64) -> Motion {
        self.at = Some(at);
        if let Some(press) = &mut self.press {
            let way = at - press.at;
            if !press.drags && way.x.hypot(way.y) > CLICK_SLOP {
                press.drags = true;
                return Motion::DragBegins(press.at);
            }
            return if press.drags { Motion::Drags(press.look.dragged(Vec2::new(way.x, way.y))) } else { Motion::Over };
        }
        let turn = edge_at(at, area);
        if turn != self.edge.map(|edge| edge.turn) {
            self.edge = turn.map(|turn| Edge { turn, since: Some(now) });
        }
        Motion::Over
    }

    /// The pointer left the view.
    pub(crate) fn left(&mut self) {
        self.at = None;
        self.edge = None;
    }

    /// The press ended or was lost; returns where it was a click.
    pub(crate) fn release(&mut self) -> Option<V2> {
        self.press.take().filter(|press| !press.drags).map(|press| press.at)
    }

    /// Where the viewer turns because the pointer rested at an edge, once per rest.
    pub(crate) fn turn(&mut self, now: f64) -> Option<Turn> {
        let edge = self.edge.as_mut()?;
        edge.since.take_if(|since| now - *since >= EDGE_REST.as_secs_f64())?;
        Some(edge.turn)
    }

    /// How long until the pointer rested long enough at an edge.
    pub(crate) fn turns_in(&self, now: f64) -> Option<Duration> {
        let since = self.edge?.since?;
        Some(Duration::from_secs_f64((since + EDGE_REST.as_secs_f64() - now).max(0.0)))
    }
}

/// The edge of `area` the point `at` lies at.
fn edge_at(at: V2, area: Rect) -> Option<Turn> {
    if at.x < area.left() + EDGE {
        Some(Turn::Left)
    } else if at.x > area.right() - EDGE {
        Some(Turn::Right)
    } else if at.y > area.bottom() - EDGE {
        Some(Turn::Down)
    } else if at.y < area.top() + EDGE {
        Some(Turn::Up)
    } else {
        None
    }
}
