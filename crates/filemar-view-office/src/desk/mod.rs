//! What stands on the desk and under it, and changes ([`Desk`]), and where ([`standing`]): the kitchen timer with its winding key and the card
//! that says what it runs for ([`timer`]), the clock [`radio`], a glass of [`water`], a cup of [`coffee`], the reading
//! [`glasses`], the calendar to tear off ([`tear_calendar`]), a [`plant`], the
//! [`sticky_pad`], and the waste [`basket`]. Cup, water and
//! glasses can be moved over the table.

mod basket;
mod coffee;
mod glasses;
mod plant;
mod radio;
mod sip;
mod standing;
mod sticky_pad;
mod tear_calendar;
mod timer;
mod water;

use crate::clockwork;
use crate::model::{Arrangement, Furnishing, Place};
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::geom::V2;
pub(crate) use glasses::Glasses;
use gpui::space::glam::{Affine3A, Vec2, Vec3};
use gpui::space::{LinearRgb, Object, Ray, Sheet};
use gpui::{AnyElement, App, px, size};
pub(crate) use plant::{LeafId, PlantPart};
use standing::seen_place;
pub(crate) use standing::{from_home, placement, seen_from};
use std::time::Duration;
pub(crate) use timer::{Grip, serve_neighbor};

/// The sheets on which something is shown.
#[derive(Clone, Copy, Debug)]
struct DeskSheets {
    radio: Sheet,
    card: Sheet,
    steam: Sheet,
    leaf: Sheet,
}

impl DeskSheets {
    fn new() -> DeskSheets {
        let sheet = |extent: V2| Sheet::new(size(px(extent.x), px(extent.y))).expect("the sheet has an area");
        DeskSheets {
            radio: sheet(radio::PIXELS),
            card: sheet(timer::CARD_PIXELS),
            steam: sheet(coffee::STEAM_PIXELS),
            leaf: sheet(tear_calendar::PIXELS),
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
    sheets: DeskSheets,
}

impl DeskLook {
    /// Where `thing` is in the room.
    pub(crate) fn placement(&self, thing: Furnishing) -> Affine3A {
        placement(thing, &self.arrangement)
    }

    /// How the timer's upper half is turned.
    pub(crate) fn dial(&self) -> timer::Dial {
        self.dial
    }

    /// The radio's display.
    pub(crate) fn display(&self) -> Object {
        radio::display(self.sheets.radio, self.placement(Furnishing::Radio))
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
    moving: Option<Moving>,
    plant: plant::Plant,
}

impl Desk {
    fn sheets(&mut self) -> DeskSheets {
        *self.sheets.get_or_insert_with(DeskSheets::new)
    }

    pub(crate) fn set_up(&mut self, arrangement: Arrangement) {
        self.arrangement = arrangement;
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
            sheets,
        }
    }

    /// What is on the sheets; the card of the timer can be used from `card`.
    pub(crate) fn elements(&mut self, card: Reach, motion: Motion, cx: &App) -> [(Sheet, AnyElement); 4] {
        let sheets = self.sheets();
        [
            (sheets.radio, radio::element(cx)),
            (sheets.card, timer::card_element(card, cx)),
            (sheets.steam, coffee::steam_element(motion, cx)),
            (sheets.leaf, tear_calendar::element()),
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

    /// Puts down what is in the hand; returns where everything stands then.
    pub(crate) fn put_down(&mut self) -> Option<Arrangement> {
        let moving = self.moving.take()?;
        self.arrangement = self.arrangement.put(moving.thing, moving.place);
        Some(self.arrangement)
    }

    /// Puts what is in the hand back to where it was.
    pub(crate) fn cancel(&mut self) -> bool {
        self.moving.take().is_some()
    }

    /// Moves `thing` so far to the right and towards the user; returns where everything stands then.
    pub(crate) fn shift(&mut self, thing: Furnishing, right: f32, near: f32) -> Arrangement {
        self.arrangement = self.arrangement.put(thing, self.arrangement.of(thing).shifted(right, near));
        self.arrangement
    }

    /// Strokes the plant with a movement of the hand of `pixels`.
    pub(crate) fn stroke(&mut self, part: PlantPart, pixels: Vec2) {
        /// Radians per pixel, and the most of one stroke.
        const RATE: Vec2 = Vec2::new(-0.005, 0.004);
        const MOST: Vec2 = Vec2::new(0.07, 0.05);
        let push = (pixels * RATE).clamp(-MOST, MOST);
        self.plant.stroke(part, Vec2::new(push.y, push.x), anim::now());
    }

    /// How long everything stays as it looks now.
    pub(crate) fn lasts(&self, motion: Motion, cx: &App) -> Duration {
        const SECOND: Duration = Duration::from_secs(1);
        let clocks = if clockwork::announcement(cx).is_some_and(|call| radio::blinks(&call)) {
            radio::BLINK
        } else if clockwork::timer(cx).is_running() {
            SECOND
        } else {
            radio::minute_lasts()
        };
        let leaves = (!self.plant.is_still()).then_some(plant::FRAME);
        let moving = [water::lasts(motion, cx), coffee::lasts(motion, cx), leaves];
        moving.into_iter().flatten().fold(clocks, Duration::min)
    }
}
