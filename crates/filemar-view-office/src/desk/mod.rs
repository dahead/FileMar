//! What stands on the desk and under it, and changes ([`Desk`]): the kitchen timer with its winding key and the card
//! that says what it runs for ([`timer`]), the clock [`radio`], a glass of [`water`], a cup of [`coffee`], the reading
//! [`glasses`], the calendar to tear off ([`tear_calendar`]), a [`plant`], and the waste [`basket`]. Cup, water and
//! glasses can be moved over the table.

mod basket;
mod coffee;
mod glasses;
mod plant;
mod radio;
mod sip;
mod tear_calendar;
mod timer;
mod water;

use crate::clockwork;
use crate::model::{DeskPlaces, DeskSpot, DeskThing};
pub(crate) use basket::{BASKET, is_over as is_over_basket};
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::geom::V2;
pub(crate) use glasses::Glasses;
use gpui::space::glam::{Affine3A, Vec2, Vec3};
use gpui::space::{Object, Ray, Sheet};
use gpui::{AnyElement, App, px, size};
pub(crate) use plant::{PLANT, PlantPart};
use std::time::Duration;
pub(crate) use tear_calendar::placement as tear_calendar_placement;
pub(crate) use timer::{Grip, TIMER, serve_neighbor};

/// The height of the table top.
const TABLE: f32 = 0.74;

/// The place in the room of `spot` on the table.
fn on_table(spot: DeskSpot) -> Vec3 {
    Vec3::new(spot.x(), TABLE, spot.z())
}

/// Where `sight` meets the table top, also beside it: to the right and towards the user.
fn table_along(sight: Ray) -> Option<Vec2> {
    let far = (TABLE - sight.origin.y) / sight.direction.y;
    let at = sight.origin + sight.direction * far;
    (far > 0.0 && far.is_finite()).then_some(Vec2::new(at.x, at.z))
}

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

/// How the things on the desk stand.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DeskLook {
    dial: timer::Dial,
    water: water::GlassLook,
    cup: coffee::CupLook,
    /// Where the glasses lie; `None` while they are worn.
    glasses: Option<DeskSpot>,
    sway: plant::Sway,
    papers: basket::Papers,
    sheets: DeskSheets,
}

impl DeskLook {
    /// How the timer's upper half is turned.
    pub(crate) fn dial(&self) -> timer::Dial {
        self.dial
    }

    /// The radio's display.
    pub(crate) fn display(&self) -> Object {
        radio::display(self.sheets.radio)
    }

    pub(crate) fn glass(&self) -> [Object; 3] {
        self.water.objects()
    }

    pub(crate) fn card(&self) -> Object {
        timer::card(self.sheets.card)
    }

    pub(crate) fn cup(&self) -> &coffee::CupLook {
        &self.cup
    }

    pub(crate) fn steam(&self) -> Option<Object> {
        self.cup.steam(self.sheets.steam)
    }

    /// How the reading glasses lie, unless they are worn.
    pub(crate) fn glasses(&self) -> Option<Affine3A> {
        self.glasses.map(glasses::placement)
    }

    /// The uppermost leaf of the calendar to tear off.
    pub(crate) fn calendar_leaf(&self) -> Object {
        tear_calendar::leaf(self.sheets.leaf)
    }

    pub(crate) fn sway(&self) -> &plant::Sway {
        &self.sway
    }

    pub(crate) fn papers(&self) -> &basket::Papers {
        &self.papers
    }
}

/// Whether the user is close enough to a thing to use what is on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Close,
    Far,
}

/// A thing the user moves over the table.
#[derive(Clone, Copy, Debug)]
struct Moving {
    thing: DeskThing,
    /// Where it stands as seen from the place of the hand.
    grip: Vec2,
    spot: DeskSpot,
}

#[derive(Default)]
pub(crate) struct Desk {
    /// Made with the first frame.
    sheets: Option<DeskSheets>,
    places: DeskPlaces,
    moving: Option<Moving>,
    plant: plant::Plant,
}

impl Desk {
    fn sheets(&mut self) -> DeskSheets {
        *self.sheets.get_or_insert_with(DeskSheets::new)
    }

    pub(crate) fn set_up(&mut self, places: DeskPlaces) {
        self.places = places;
    }

    /// How everything looks now to a user whose eyes are at `eye`.
    pub(crate) fn look(&mut self, eye: Vec3, glasses: Glasses, motion: Motion, cx: &App) -> DeskLook {
        let sheets = self.sheets();
        let places = self.moving.map_or(self.places, |moving| self.places.held(moving.thing, moving.spot));
        DeskLook {
            dial: timer::Dial::now(cx),
            water: water::GlassLook::now(places.of(DeskThing::Water), motion, cx),
            cup: coffee::CupLook::now(places.of(DeskThing::Cup), eye, motion, cx),
            glasses: match glasses {
                Glasses::OnDesk => Some(places.of(DeskThing::Glasses)),
                Glasses::Worn => None,
            },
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

    /// Takes `thing` into the hand where `sight` meets the table.
    pub(crate) fn grab(&mut self, thing: DeskThing, sight: Ray) {
        let spot = self.places.of(thing);
        self.moving = table_along(sight).map(|at| Moving { thing, grip: Vec2::new(spot.x(), spot.z()) - at, spot });
    }

    pub(crate) fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    /// The hand moves to where `sight` meets the table.
    pub(crate) fn carry(&mut self, sight: Ray) {
        if let (Some(moving), Some(at)) = (&mut self.moving, table_along(sight)) {
            let at = at + moving.grip;
            moving.spot = DeskSpot::new(at.x, at.y);
        }
    }

    /// Puts down what is in the hand; returns where everything stands then.
    pub(crate) fn put_down(&mut self) -> Option<DeskPlaces> {
        let moving = self.moving.take()?;
        self.places = self.places.put(moving.thing, moving.spot);
        Some(self.places)
    }

    /// Puts what is in the hand back to where it was.
    pub(crate) fn cancel(&mut self) -> bool {
        self.moving.take().is_some()
    }

    /// Moves `thing` so far to the right and towards the user; returns where everything stands then.
    pub(crate) fn shift(&mut self, thing: DeskThing, right: f32, near: f32) -> DeskPlaces {
        self.places = self.places.put(thing, self.places.of(thing).shifted(right, near));
        self.places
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
