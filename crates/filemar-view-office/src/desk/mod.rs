//! What stands on the desk and under it, and changes ([`Desk`]), and where ([`standing`]): the kitchen timer with
//! its winding key and the card that says what it runs for ([`timer`]), the clock [`radio`], a glass of [`water`],
//! a cup of [`coffee`], the reading [`glasses`], the calendar to tear off ([`tear_calendar`]), a [`plant`], the
//! [`sticky_pad`], the [`tape_measure`], and the waste [`basket`]. The [`wall_clock`] hangs above it. Each of them can be moved and turned while the
//! user places things ([`Handling`]).

mod basket;
mod coffee;
mod glasses;
mod plant;
mod put_down;
mod radio;
mod sip;
mod standing;
mod sticky_pad;
mod tape_measure;
mod tear_calendar;
mod timer;
mod wall_clock;
mod water;

use crate::clockwork;
use crate::model::{Arrangement, FrameCount, Furnishing, Place};
use filemar_audio::sound::Sound;
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::geom::V2;
pub(crate) use glasses::Glasses;
use gpui::space::glam::{Affine3A, Vec2, Vec3};
use gpui::space::{LinearRgb, Object, Ray, Sheet};
use gpui::{AnyElement, App, px, size};
pub(crate) use plant::{LeafId, PlantPart};
pub(crate) use sip::SIP;
pub(crate) use standing::{TABLE, from_home, placement, seen_from, seen_place};
use std::time::Duration;
pub(crate) use timer::{Grip, take_up_neighbor};

/// The sheets on which something is shown.
#[derive(Clone, Copy, Debug)]
struct DeskSheets {
    radio: Sheet,
    card: Sheet,
    steam: Sheet,
    leaf: Sheet,
    tape: Sheet,
    label: Sheet,
    clock: Sheet,
}

impl DeskSheets {
    fn new() -> DeskSheets {
        let sheet = |extent: V2| Sheet::new(size(px(extent.x), px(extent.y))).expect("the sheet has an area");
        DeskSheets {
            radio: sheet(radio::PIXELS),
            card: sheet(timer::CARD_PIXELS),
            steam: sheet(coffee::STEAM_PIXELS),
            leaf: sheet(tear_calendar::PIXELS),
            tape: sheet(tape_measure::TAPE_PIXELS),
            label: sheet(tape_measure::LABEL_PIXELS),
            clock: sheet(wall_clock::PIXELS),
        }
    }
}

impl PartialEq for DeskSheets {
    fn eq(&self, other: &DeskSheets) -> bool {
        // They are made together.
        self.radio.id() == other.radio.id()
    }
}

/// How the things stand and look.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DeskLook {
    arrangement: Arrangement,
    dial: timer::Dial,
    water: water::GlassLook,
    cup: coffee::CupLook,
    glasses: Glasses,
    sway: plant::Sway,
    papers: basket::Papers,
    tape: tape_measure::TapeLook,
    sheets: DeskSheets,
}

impl DeskLook {
    /// Where `thing` is in the room.
    pub(crate) fn placement(&self, thing: Furnishing) -> Affine3A {
        placement(thing, &self.arrangement)
    }

    /// The tape of the tape measure and its label.
    pub(crate) fn tape(&self) -> [Object; 4] {
        self.tape.objects(self.sheets.tape, self.sheets.label)
    }

    /// How the timer's upper half is turned.
    pub(crate) fn dial(&self) -> timer::Dial {
        self.dial
    }

    /// The radio's display.
    pub(crate) fn display(&self) -> Object {
        radio::display(self.sheets.radio, self.placement(Furnishing::Radio))
    }

    /// The clock on the wall.
    pub(crate) fn wall_clock(&self) -> [Object; 2] {
        wall_clock::objects(self.sheets.clock, self.placement(Furnishing::WallClock))
    }

    pub(crate) fn glass(&self) -> [Object; 3] {
        self.water.objects()
    }

    pub(crate) fn card(&self) -> Object {
        timer::card(self.sheets.card, self.placement(Furnishing::Timer))
    }

    pub(crate) fn cup(&self) -> &coffee::CupLook {
        &self.cup
    }

    pub(crate) fn steam(&self) -> Option<Object> {
        self.cup.steam(self.sheets.steam)
    }

    /// How the reading glasses lie, unless they are worn.
    pub(crate) fn glasses(&self) -> Option<Affine3A> {
        match self.glasses {
            Glasses::OnDesk => Some(glasses::placement(self.placement(Furnishing::Glasses))),
            Glasses::Worn => None,
        }
    }

    /// How the calendar to tear off stands.
    pub(crate) fn tear_calendar(&self) -> Affine3A {
        tear_calendar::placement(self.placement(Furnishing::TearCalendar))
    }

    /// The uppermost leaf of the calendar to tear off.
    pub(crate) fn calendar_leaf(&self) -> Object {
        tear_calendar::leaf(self.sheets.leaf, self.placement(Furnishing::TearCalendar))
    }

    pub(crate) fn sticky_pad(&self) -> [Object; 5] {
        sticky_pad::layers(self.placement(Furnishing::StickyPad))
    }

    pub(crate) fn sway(&self) -> &plant::Sway {
        &self.sway
    }

    /// The color of each paper in the waste basket with its place in the room.
    pub(crate) fn papers(&self) -> impl Iterator<Item = (LinearRgb, Affine3A)> + '_ {
        let basket = self.placement(Furnishing::Basket);
        self.papers.placed().map(move |(color, at)| (color, basket * at))
    }
}

/// Whether the user is close enough to a thing to use what is on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Close,
    Far,
}

/// What the user does with the things in the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Handling {
    /// They use them; each stays where it is.
    #[default]
    Using,
    /// They move and turn them, and use none.
    Placing,
}

/// The user put a thing somewhere else.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moved {
    pub(crate) thing: Furnishing,
    pub(crate) before: Place,
    pub(crate) after: Place,
}

/// A thing the user moves over what it stands on.
#[derive(Clone, Copy, Debug)]
struct Moving {
    thing: Furnishing,
    /// Where it stands as seen from the place of the hand.
    grip: Vec2,
    place: Place,
}

#[derive(Default)]
pub(crate) struct Desk {
    /// Made with the first frame.
    sheets: Option<DeskSheets>,
    arrangement: Arrangement,
    /// How many picture frames there are; the others take no room.
    frames: FrameCount,
    moving: Option<Moving>,
    handling: Handling,
    tape: tape_measure::Tape,
    plant: plant::Plant,
}

impl Desk {
    fn sheets(&mut self) -> DeskSheets {
        *self.sheets.get_or_insert_with(DeskSheets::new)
    }

    pub(crate) fn set_up(&mut self, arrangement: Arrangement) {
        self.arrangement = arrangement;
    }

    /// So many picture frames are there from now on.
    pub(crate) fn set_frames(&mut self, frames: FrameCount) {
        self.frames = frames;
    }

    /// Whether `thing` is in the room.
    pub(crate) fn has(&self, thing: Furnishing) -> bool {
        self.frames.is_there(thing)
    }

    pub(crate) fn handling(&self) -> Handling {
        self.handling
    }

    /// Begins or ends placing things; returns what the user does from now on.
    pub(crate) fn switch_handling(&mut self) -> Handling {
        self.moving = None;
        self.handling = match self.handling {
            Handling::Using => Handling::Placing,
            Handling::Placing => Handling::Using,
        };
        self.tape.moves(anim::now());
        self.handling
    }

    /// The user goes away: nothing stays in their hand.
    pub(crate) fn leave(&mut self) {
        (self.moving, self.handling, self.tape) = Default::default();
    }

    /// The thing in the hand.
    pub(crate) fn held(&self) -> Option<Furnishing> {
        self.moving.map(|moving| moving.thing)
    }

    /// Where everything is, with what is in the hand.
    pub(crate) fn arrangement(&self) -> Arrangement {
        self.moving.map_or(self.arrangement, |moving| self.arrangement.held(moving.thing, moving.place))
    }

    /// Where `thing` is in the room.
    pub(crate) fn placement(&self, thing: Furnishing) -> Affine3A {
        placement(thing, &self.arrangement())
    }

    /// Whether what is held along `sight` is over the waste basket or in it.
    pub(crate) fn is_over_basket(&self, sight: Ray) -> bool {
        basket::is_over(sight, self.placement(Furnishing::Basket).translation.into())
    }

    /// How everything looks now to a user whose eyes are at `eye`.
    pub(crate) fn look(&mut self, eye: Vec3, glasses: Glasses, motion: Motion, cx: &App) -> DeskLook {
        let sheets = self.sheets();
        let arrangement = self.arrangement();
        let stands = |thing| placement(thing, &arrangement);
        DeskLook {
            arrangement,
            dial: timer::Dial::now(cx),
            water: water::GlassLook::now(stands(Furnishing::Water), motion, cx),
            cup: coffee::CupLook::now(stands(Furnishing::Cup), eye, motion, cx),
            glasses,
            sway: self.plant.step(anim::now(), motion),
            papers: basket::Papers::now(cx),
            tape: tape_measure::TapeLook::now(
                stands(Furnishing::TapeMeasure),
                self.tape,
                self.handling,
                anim::now(),
                motion,
            ),
            sheets,
        }
    }

    /// What is on the sheets; the card of the timer can be used from `card`.
    pub(crate) fn elements(&mut self, card: Reach, motion: Motion, cx: &App) -> [(Sheet, AnyElement); 7] {
        let sheets = self.sheets();
        [
            (sheets.radio, radio::element(motion, cx)),
            (sheets.card, timer::card_element(card, cx)),
            (sheets.steam, coffee::steam_element(motion, cx)),
            (sheets.leaf, tear_calendar::element()),
            (sheets.tape, tape_measure::tape_element()),
            (sheets.label, tape_measure::label_element()),
            (sheets.clock, wall_clock::element(motion)),
        ]
    }

    /// Takes `thing` into the hand where `sight` meets what it stands on.
    pub(crate) fn grab(&mut self, thing: Furnishing, sight: Ray) {
        let place = self.arrangement.of(thing);
        let grip = seen_place(thing.base(), sight).map(|at| Vec2::new(place.x(), place.z()) - at);
        self.moving = grip.map(|grip| Moving { thing, grip, place });
    }

    pub(crate) fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    /// The hand moves to where `sight` meets what the held thing stands on.
    pub(crate) fn carry(&mut self, sight: Ray) {
        if let Some(moving) = &mut self.moving
            && let Some(at) = seen_place(moving.thing.base(), sight)
        {
            let way = at + moving.grip - Vec2::new(moving.place.x(), moving.place.z());
            moving.place = moving.place.shifted(way.x, way.y);
        }
    }

    /// Puts down what is in the hand; returns how it was moved by that, if it was.
    pub(crate) fn put_down(&mut self) -> Option<Moved> {
        let moving = self.moving.take()?;
        self.put(moving.thing, moving.place)
    }

    /// Puts `thing` at `place`, or where there is room beside it.
    fn put(&mut self, thing: Furnishing, place: Place) -> Option<Moved> {
        let before = self.arrangement.of(thing);
        self.arrangement = self.arrangement.put(thing, place, self.frames);
        let after = self.arrangement.of(thing);
        (before != after).then_some(Moved { thing, before, after })
    }

    /// Puts what is in the hand back to where it was.
    pub(crate) fn cancel(&mut self) -> bool {
        self.moving.take().is_some()
    }

    /// Moves `thing` so far to the right and towards the user.
    pub(crate) fn shift(&mut self, thing: Furnishing, right: f32, near: f32) -> Option<Moved> {
        self.put(thing, self.arrangement.of(thing).shifted(right, near))
    }

    /// Turns what is in the hand, or else `thing`, by `steps`; what is in the hand is not put down yet.
    pub(crate) fn turn(&mut self, thing: Furnishing, steps: i8) -> Option<Moved> {
        if let Some(moving) = &mut self.moving {
            if moving.thing.turns() {
                moving.place = moving.place.turned(steps);
            }
            return None;
        }
        let turned = thing.turns().then(|| self.arrangement.of(thing).turned(steps))?;
        self.put(thing, turned)
    }

    /// Strokes the plant with a movement of the hand of `pixels`; returns what is heard of it, if it is anything new.
    pub(crate) fn stroke(&mut self, part: PlantPart, pixels: Vec2) -> Option<Sound> {
        /// Radians per pixel, and the most of one stroke.
        const RATE: Vec2 = Vec2::new(-0.005, 0.004);
        const MOST: Vec2 = Vec2::new(0.07, 0.05);
        let push = (pixels * RATE).clamp(-MOST, MOST);
        let now = anim::now();
        self.plant.stroke(part, Vec2::new(push.y, push.x), now);
        self.plant.rustles().then_some(Sound::Leaves)
    }

    /// How long everything stays as it looks now.
    pub(crate) fn lasts(&self, motion: Motion, cx: &App) -> Duration {
        const SECOND: Duration = Duration::from_secs(1);
        let timer = clockwork::timer(cx).is_running().then_some(SECOND);
        let leaves = (!self.plant.is_still()).then_some(plant::FRAME);
        let hands = Some(wall_clock::lasts(motion));
        let moving = [
            hands,
            timer,
            water::lasts(motion, cx),
            coffee::lasts(motion, cx),
            leaves,
            self.tape.lasts(anim::now(), motion),
        ];
        moving.into_iter().flatten().fold(radio::lasts(motion, cx), Duration::min)
    }
}
