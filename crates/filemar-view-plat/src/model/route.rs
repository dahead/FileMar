//! A route through a level: the quickest way from one place to another over platforms, through floors, by lift and by
//! spring, found by a search over the floors. It is played by giving the character's body the input a user would
//! give, so whoever runs it keeps to the same rules. A [`Trip`] is the run to a goal: it plans the route once there is
//! ground under the feet, plans anew when something went differently, and says when the goal is too far to run to.

use super::body::{Body, Facing, Input, JUMP_HEIGHT, LIFT_SPEED, Pace, RUN};
use super::level::{LEDGE, Level, STEP, Span};
use super::section::{Climb, Lift};
use super::spot::Spot;
use super::storey::SAME_HEIGHT;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

/// The longest route the character runs (seconds); to what is farther it does not run.
pub(crate) const QUICK: f32 = 2.0;
/// How far inside a floor's end a jump starts and lands (tiles).
const INSET: f32 = 0.35;
/// The widest gap that is jumped over (tiles).
const GAP_MAX: f32 = 2.2;
/// The highest rise a jump is planned for: a little less than it reaches (tiles).
const RISE_MAX: f32 = JUMP_HEIGHT - 0.3;
/// How far a jump over a gap rises above the higher of both floors: not up to the storey over it (tiles).
const HOP_HEIGHT: f32 = 1.7;
/// How long the character goes on rising at its speed once the jump key is let go (seconds).
const COAST: f32 = 0.03;
/// How long it takes to get up to speed, and to set off on anything but a walk (seconds).
const START_UP: f32 = 0.1;
/// How near a place the character counts as there (tiles).
const NEAR: f32 = 0.2;
/// Running past the start of a jump over a gap: how far ahead it jumps already (seconds).
const AHEAD: f32 = 0.05;
/// How far ahead of the point where braking has to begin it begins (seconds).
const BRAKE_AHEAD: f32 = 0.02;
/// How far beside a shaft or a spring one jumps or drops between ground and tunnels (tiles).
const BESIDE: f32 = 0.5;
/// How finely the search tells places on a floor apart (steps per tile).
const FINE: f32 = 4.0;
/// How often a trip is planned anew before the goal counts as too far, and how long it may take against what was
/// allowed for it.
const DETOURS: u32 = 3;
const DELAY: f32 = 2.0;

/// How a leg of a route is done; the walk to its start belongs to it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// A full jump onto a floor above.
    Jump,
    /// A low jump over a gap to a floor about as high.
    Hop,
    /// Through the floor to the one below.
    Drop,
    /// By lift.
    Ride(Climb),
    /// Thrown up by a spring.
    Launch,
}

/// A leg of a route.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Leg {
    from: Spot,
    to: Spot,
    way: Way,
}

impl Leg {
    /// How long it takes from its start (seconds).
    fn time(&self) -> f32 {
        let rise = self.from.y - self.to.y;
        START_UP
            + match self.way {
                Way::Jump => Body::air_time(JUMP_HEIGHT, rise),
                Way::Hop => Body::air_time(self.apex(), rise),
                Way::Drop => Body::air_time(0.0, rise),
                Way::Ride(_) => rise.abs() / LIFT_SPEED,
                Way::Launch => Body::launch_time(rise),
            }
    }

    /// How high over its start a jump over a gap rises.
    fn apex(&self) -> f32 {
        (self.from.y - self.to.y).max(0.0) + HOP_HEIGHT
    }

    /// Whether `body`, standing on the floor it starts from, can set off.
    fn ready(&self, level: &Level, body: &Body) -> bool {
        let gap = (self.from.x - body.x()).abs();
        match self.way {
            Way::Jump | Way::Drop => gap <= NEAR,
            Way::Hop => gap <= NEAR.max(body.vx().abs() * AHEAD),
            Way::Ride(_) => level.lift_at(body.x()).is_some_and(|l| l.shaft.contains(self.from.x)),
            Way::Launch => level.spring_at(body.spot()).is_some(),
        }
    }

    /// Whether the walk to its start ends there (else it is passed at full speed).
    fn stops_first(&self) -> bool {
        match self.way {
            Way::Jump | Way::Drop | Way::Launch => true,
            Way::Hop | Way::Ride(_) => false,
        }
    }

    /// The keys that set `body` off.
    fn set_off(&self, body: &Body) -> Input {
        let steered = steer(body, self.to.x, true);
        match self.way {
            Way::Jump | Way::Hop => Input { jump_pressed: true, jump_held: true, ..steered },
            Way::Drop => Input { drop: true, ..steered },
            Way::Ride(climb) => Input {
                climb: Some(climb),
                up_pressed: climb == Climb::Up,
                drop: climb == Climb::Down,
                ..Input::default()
            },
            Way::Launch => Input { up_pressed: true, ..Input::default() },
        }
    }

    /// The keys that keep `body` on its way.
    fn go_on(&self, level: &Level, body: &Body) -> Input {
        let steered = steer(body, self.to.x, true);
        match self.way {
            Way::Jump => Input { jump_held: true, ..steered },
            Way::Hop => {
                let risen = self.from.y - body.y() - body.vy() * COAST;
                Input { jump_held: risen < self.apex(), ..steered }
            }
            Way::Drop | Way::Launch => steered,
            Way::Ride(climb) => {
                // Held past the stops on the way, let go before the last one.
                let (above, below) = (body.y().min(self.to.y), body.y().max(self.to.y));
                let between = |y: f32| y > above + SAME_HEIGHT && y < below;
                let held = level.lift_at(body.x()).is_some_and(|l| l.stops().any(between));
                Input { climb: held.then_some(climb), ..Input::default() }
            }
        }
    }
}

/// The keys that bring `body` to `x`, standing there in the end if it `stops`.
fn steer(body: &Body, x: f32, stops: bool) -> Input {
    let (dx, speed) = (x - body.x(), body.vx().abs());
    let coming = body.vx() * dx > 0.0;
    let brakes = stops && coming && dx.abs() <= body.braking_distance() + speed * BRAKE_AHEAD;
    let dir = (dx.abs() > NEAR / 2.0 && !brakes).then(|| Facing::of(dx));
    Input { dir, run: true, ..Input::default() }
}

/// What a route or a trip asks for in a step.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Guidance {
    /// These keys.
    Go(Input),
    /// The goal is reached.
    There,
    /// The goal cannot be reached this way (a route) or not in the time allowed (a trip).
    Off,
}

/// Where a route is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    /// On the way to the start of the next leg, or to the goal.
    Walking,
    /// In the middle of the leg.
    OnLeg,
}

/// The quickest way to a place.
#[derive(Clone, Debug)]
pub(super) struct Route {
    /// The legs still to go, the next one last.
    legs: Vec<Leg>,
    goal: Spot,
    progress: Progress,
}

impl Route {
    /// The quickest route in `level` from `from` to `to`, both on floors, that takes at most `within` seconds.
    pub(super) fn find(level: &Level, from: Spot, to: Spot, within: f32) -> Option<Route> {
        Search::new(level, to).run(from, within)
    }

    /// The keys for the next step of `body`.
    fn guide(&mut self, level: &Level, body: &Body) -> Guidance {
        while let Some(&leg) = self.legs.last() {
            match self.progress {
                Progress::Walking if !body.grounded() => return Guidance::Go(steer(body, leg.from.x, true)),
                Progress::Walking if (body.y() - leg.from.y).abs() > STEP => return Guidance::Off,
                Progress::Walking if leg.ready(level, body) => {
                    self.progress = Progress::OnLeg;
                    return Guidance::Go(leg.set_off(body));
                }
                Progress::Walking => return Guidance::Go(steer(body, leg.from.x, leg.stops_first())),
                Progress::OnLeg if !body.grounded() => return Guidance::Go(leg.go_on(level, body)),
                Progress::OnLeg if (body.y() - leg.to.y).abs() < SAME_HEIGHT => {
                    self.legs.pop();
                    self.progress = Progress::Walking;
                }
                Progress::OnLeg => match leg.way {
                    // It stopped on the way: on it goes.
                    Way::Ride(_) => return Guidance::Go(leg.set_off(body)),
                    Way::Jump | Way::Hop | Way::Drop | Way::Launch => return Guidance::Off,
                },
            }
        }
        if !body.grounded() {
            Guidance::Go(steer(body, self.goal.x, true))
        } else if (body.y() - self.goal.y).abs() > STEP {
            Guidance::Off
        } else if (body.x() - self.goal.x).abs() <= NEAR {
            Guidance::There
        } else {
            Guidance::Go(steer(body, self.goal.x, true))
        }
    }
}

/// A run to a goal.
#[derive(Clone, Debug)]
pub(crate) struct Trip {
    goal: Spot,
    /// The longest route that is run (seconds).
    patience: f32,
    /// `None`: planned once the feet are on a floor.
    route: Option<Route>,
    /// How long it has taken, and how often it was planned anew.
    time: f32,
    detours: u32,
}

impl Trip {
    /// The trip to `goal`, if that takes at most `patience` seconds.
    pub(crate) fn new(goal: Spot, patience: f32) -> Trip {
        Trip { goal, patience, route: None, time: 0.0, detours: 0 }
    }

    pub(crate) fn goal(&self) -> Spot {
        self.goal
    }

    /// The goal moved to `goal`.
    pub(crate) fn turn_to(&mut self, goal: Spot) {
        if goal != self.goal {
            *self = Trip::new(goal, self.patience);
        }
    }

    /// The level was laid out anew: the way is looked for again.
    pub(crate) fn plan_anew(&mut self) {
        self.route = None;
    }

    /// The keys for the next step of `body`, `dt` seconds long.
    pub(crate) fn guide(&mut self, level: &Level, body: &Body, pace: Pace, dt: f32) -> Guidance {
        self.time += dt;
        if self.time > self.patience * DELAY || self.detours > DETOURS {
            return Guidance::Off;
        }
        if self.route.is_none() {
            if !body.grounded() {
                return Guidance::Go(Input { jump_held: true, pace, ..Input::default() });
            }
            self.route = Route::find(level, body.spot(), self.goal, self.patience);
        }
        let Some(route) = &mut self.route else { return Guidance::Off };
        match route.guide(level, body) {
            Guidance::Go(input) => Guidance::Go(Input { pace, ..input }),
            Guidance::There => Guidance::There,
            Guidance::Off => {
                self.route = None;
                self.detours += 1;
                Guidance::Go(Input { pace, ..Input::default() })
            }
        }
    }
}

/// What a floor is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FloorKind {
    /// The ground or a tunnel's: it runs through the whole level.
    Long,
    /// A platform in the air.
    Deck,
    /// A lift's cabin at one of its stops beside a platform.
    Cabin,
}

/// A floor one can stand on.
#[derive(Clone, Copy, Debug)]
struct Floor {
    span: Span,
    y: f32,
    kind: FloorKind,
}

impl Floor {
    /// Whether `spot` is on it.
    fn holds(&self, spot: Spot) -> bool {
        (self.y - spot.y).abs() < SAME_HEIGHT && self.span.carries(spot.x)
    }

    /// The place on it nearest to `x`, not too near its ends.
    fn near(&self, x: f32) -> Spot {
        Spot { x: within(self.span.x0 + INSET, self.span.x1 - INSET, x), y: self.y }
    }
}

/// `x` moved between `lo` and `hi`; their middle when there is no room between them.
fn within(lo: f32, hi: f32, x: f32) -> f32 {
    if lo < hi { x.clamp(lo, hi) } else { f32::midpoint(lo, hi) }
}

/// A place the search came to: on which floor, after how long, and how it got there (from which place, by which leg;
/// no leg: walked over from the floor beside).
#[derive(Clone, Copy, Debug)]
struct Reached {
    floor: usize,
    x: f32,
    time: f32,
    from: Option<usize>,
    leg: Option<Leg>,
}

/// What the search looks at next: the quickest first.
#[derive(Clone, Copy, Debug)]
struct Open {
    time: f32,
    place: usize,
    /// The goal, reached from this place by walking.
    goal: bool,
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    /// A heap gives out its greatest first: that is the quickest.
    fn cmp(&self, other: &Self) -> Ordering {
        other.time.total_cmp(&self.time)
    }
}

/// The search for the quickest route to a goal.
struct Search<'a> {
    level: &'a Level,
    floors: Vec<Floor>,
    goal: Spot,
    places: Vec<Reached>,
    open: BinaryHeap<Open>,
}

impl<'a> Search<'a> {
    fn new(level: &'a Level, goal: Spot) -> Self {
        let whole = Span { x0: 0.0, x1: level.width };
        let long = level.long_floors().map(|y| Floor { span: whole, y, kind: FloorKind::Long });
        let decks = level.platforms.iter().filter(|p| p.floats());
        let decks = decks.map(|p| Floor { span: p.span, y: p.y, kind: FloorKind::Deck });
        let mut floors: Vec<Floor> = long.chain(decks).collect();
        for lift in level.lifts() {
            let beside_decks = lift.stops().filter(|&y| !level.long_floors().any(|l| (l - y).abs() < SAME_HEIGHT));
            floors.extend(beside_decks.map(|y| Floor { span: lift.shaft, y, kind: FloorKind::Cabin }));
        }
        Search { level, floors, goal, places: Vec::new(), open: BinaryHeap::new() }
    }

    fn run(mut self, from: Spot, within: f32) -> Option<Route> {
        for floor in 0..self.floors.len() {
            if self.floors[floor].holds(from) {
                self.reach(Reached { floor, x: from.x, time: 0.0, from: None, leg: None });
            }
        }
        let mut seen: HashSet<(usize, i32)> = HashSet::new();
        while let Some(Open { time, place, goal }) = self.open.pop() {
            if time > within {
                return None;
            }
            if goal {
                return Some(self.route_to(place));
            }
            let at = self.places[place];
            if seen.insert((at.floor, (at.x * FINE).round() as i32)) {
                self.go_on_from(place, at);
            }
        }
        None
    }

    /// The route whose last leg ends at `place`.
    fn route_to(&self, place: usize) -> Route {
        let back = std::iter::successors(Some(place), |&k| self.places[k].from);
        let legs = back.filter_map(|k| self.places[k].leg).collect();
        Route { legs, goal: self.goal, progress: Progress::Walking }
    }

    /// Notes a place come to, and the goal where it is on the same floor.
    fn reach(&mut self, at: Reached) {
        let place = self.places.len();
        self.places.push(at);
        self.open.push(Open { time: at.time, place, goal: false });
        if self.floors[at.floor].holds(self.goal) {
            let time = at.time + walk_time(at.x, self.goal.x);
            self.open.push(Open { time, place, goal: true });
        }
    }

    /// Notes where `leg`, taken from `place`, ends on `floor`.
    fn take(&mut self, place: usize, floor: usize, leg: Leg) {
        let at = self.places[place];
        let time = at.time + walk_time(at.x, leg.from.x) + leg.time();
        self.reach(Reached { floor, x: leg.to.x, time, from: Some(place), leg: Some(leg) });
    }

    /// Notes every floor that can be come to from `at`.
    fn go_on_from(&mut self, place: usize, at: Reached) {
        let here = self.floors[at.floor];
        // Every leg starts as near as possible to where one is, or to where one wants to go.
        let wishes = [at.x, self.goal.x];
        for floor in (0..self.floors.len()).filter(|&f| f != at.floor) {
            let there = self.floors[floor];
            let rise = here.y - there.y;
            // Farther apart than a storey: no jump or drop leads there.
            if rise > RISE_MAX || (rise < -STEP && here.kind == FloorKind::Cabin) {
                continue;
            }
            let gap = (there.span.x0 - here.span.x1).max(here.span.x0 - there.span.x1).max(0.0);
            if rise.abs() <= STEP {
                if gap < LEDGE {
                    let edge = there.near(at.x).x;
                    let time = at.time + walk_time(at.x, edge);
                    self.reach(Reached { floor, x: edge, time, from: Some(place), leg: None });
                } else if gap <= GAP_MAX {
                    let from = here.near(there.near(at.x).x);
                    self.take(place, floor, Leg { from, to: there.near(from.x), way: Way::Hop });
                }
            } else if rise > 0.0 {
                // Up in a shaft one rides.
                if gap > GAP_MAX || here.kind == FloorKind::Cabin || there.kind == FloorKind::Cabin {
                    continue;
                }
                for wish in wishes {
                    let to = there.near(self.crossing(&here, &there, wish));
                    self.take(place, floor, Leg { from: here.near(to.x), to, way: Way::Jump });
                }
            } else if gap == 0.0 && there.kind != FloorKind::Cabin {
                for wish in wishes {
                    let from = here.near(self.crossing(&here, &there, wish));
                    let to = Spot { y: there.y, ..from };
                    let under = self.level.floor_under(Spot { y: here.y + STEP, ..from });
                    if there.holds(to) && under.y == there.y {
                        self.take(place, floor, Leg { from, to, way: Way::Drop });
                    }
                }
            }
        }
        self.lifts_and_springs(place, at, here);
    }

    /// Where to pass from `here` to `there`, over or under it, near `wish`.
    fn crossing(&self, here: &Floor, there: &Floor, wish: f32) -> f32 {
        if here.kind == FloorKind::Long && there.kind == FloorKind::Long {
            self.level.beside_shaft(wish, BESIDE)
        } else {
            let (lo, hi) = (here.span.x0.max(there.span.x0), here.span.x1.min(there.span.x1));
            within(lo + INSET, hi - INSET, wish)
        }
    }

    /// Notes where the lifts and springs of floor `here` lead.
    fn lifts_and_springs(&mut self, place: usize, at: Reached, here: Floor) {
        let level = self.level;
        let boards = |l: &&Lift| here.kind != FloorKind::Deck && here.holds(Spot { x: l.middle(), y: here.y });
        for lift in level.lifts().filter(boards) {
            let from = Spot { x: within(lift.shaft.x0 + INSET, lift.shaft.x1 - INSET, at.x), y: here.y };
            for y in lift.stops().filter(|y| (y - here.y).abs() > SAME_HEIGHT) {
                let to = Spot { y, ..from };
                let way = Way::Ride(if y < here.y { Climb::Up } else { Climb::Down });
                if let Some(floor) = self.floors.iter().position(|f| f.kind != FloorKind::Deck && f.holds(to)) {
                    self.take(place, floor, Leg { from, to, way });
                }
            }
        }
        for spring in level.sections.iter().filter_map(|s| s.spring).filter(|s| here.holds(s.spot)) {
            let to = Spot { y: spring.top, ..spring.spot };
            if let Some(floor) = self.floors.iter().position(|f| f.kind == FloorKind::Deck && f.holds(to)) {
                self.take(place, floor, Leg { from: spring.spot, to, way: Way::Launch });
            }
        }
    }
}

/// How long it takes to run from `a` to `b` (seconds).
fn walk_time(a: f32, b: f32) -> f32 {
    let way = (a - b).abs();
    if way <= NEAR { 0.0 } else { START_UP + way / RUN }
}
