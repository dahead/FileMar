//! The room ([`Room`]) in meters, x to the right, y up and z towards the viewer; the wall with the pinboard is at
//! z = 0. Its [`models`] stay the same, the [`cables`] follow the computer, the [`light`] comes from the sun and the sky
//! [`outside`], which follow the time of day and the season, and from the lamps. Its picture is built again only when one of these
//! changes.

mod cables;
mod light;
mod meadow;
mod models;
mod outside;
mod screen;
mod season_look;
mod sky;
mod tree;
mod vignette;

use crate::board::Pinned;
use crate::computer::Power;
use crate::desk::{DeskLook, LeafId};
use crate::model::{Daylight, DeskPaper, Furnishing, Season};
use crate::papers::Papers;
use crate::viewer::Stand;
use cables::Cables;
use gpui::App;
use gpui::space::glam::Vec3;
use gpui::space::{Body, Object, Ray, Sheet, SheetId, Space, Vertex};
use meadow::Land;
use models::Models;
pub(crate) use screen::{SCREEN_SIZE, pane, screen_front, screen_middle};
use std::f32::consts::TAU;
use std::sync::Arc;
pub(crate) use vignette::vignette;

/// Where the left wall with the window stands.
pub(crate) const LEFT_WALL: f32 = -2.5;
/// The pinboard's cork inside its frame.
pub(crate) const BOARD_WIDTH: f32 = 1.839;
pub(crate) const BOARD_HEIGHT: f32 = 1.1;

/// A lamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lamp {
    On,
    Off,
}

impl Lamp {
    fn switched(self) -> Lamp {
        match self {
            Lamp::On => Lamp::Off,
            Lamp::Off => Lamp::On,
        }
    }

    /// The lamp as one finds it when coming in.
    fn found_in(daylight: Daylight) -> Lamp {
        if daylight.is_dark() { Lamp::On } else { Lamp::Off }
    }
}

/// The lamp under the ceiling and the one on the desk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lamps {
    ceiling: Lamp,
    desk: Lamp,
}

impl Lamps {
    /// As one finds them when coming in.
    fn found_in(daylight: Daylight) -> Lamps {
        Lamps { ceiling: Lamp::found_in(daylight), desk: Lamp::Off }
    }
}

/// Whether one sees well in the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Brightness {
    /// By daylight or a lamp.
    Lit,
    /// It is dark outside, and no lamp is on.
    Dark,
}

/// Something in the room that a click uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Thing {
    LightSwitch,
    Window,
    /// One of the furnishings, wherever it has no part of its own below.
    Standing(Furnishing),
    /// Brings the viewer close to the timer.
    WindingKey,
    /// Says what the timer runs for.
    TimerCard,
    /// A leaf of the plant.
    Leaf(LeafId),
    /// Something that hangs on the pinboard.
    Pinned(Pinned),
    /// A paper of the project on the desk.
    Document(DeskPaper),
    /// The table itself.
    Table,
}

impl Thing {
    /// Whether it is so small or thin that it is easily missed.
    fn is_small(&self) -> bool {
        match self {
            Thing::WindingKey | Thing::LightSwitch => true,
            Thing::Standing(thing) => matches!(thing, Furnishing::Glasses | Furnishing::Mouse | Furnishing::Basket),
            Thing::Window | Thing::TimerCard | Thing::Leaf(_) => false,
            Thing::Pinned(_) | Thing::Document(_) | Thing::Table => false,
        }
    }

    /// The furnishing it is or belongs to.
    pub(crate) fn furnishing(&self) -> Option<Furnishing> {
        match self {
            Thing::Standing(furnishing) => Some(*furnishing),
            Thing::WindingKey | Thing::TimerCard => Some(Furnishing::Timer),
            Thing::Leaf(_) => Some(Furnishing::Plant),
            Thing::Pinned(_) => Some(Furnishing::Pinboard),
            Thing::LightSwitch | Thing::Window | Thing::Document(_) | Thing::Table => None,
        }
    }

    /// Where one stands close to it; `None` for a sheet on the board or the desk, which is used itself.
    pub(crate) fn close_stand(&self) -> Option<Stand> {
        match self {
            Thing::LightSwitch => Some(Stand::Door),
            Thing::Window => Some(Stand::Window),
            Thing::Standing(Furnishing::Pinboard) => Some(Stand::Pinboard),
            Thing::Pinned(_) | Thing::Document(_) => None,
            Thing::Table => Some(Stand::Desk),
            Thing::Standing(_) | Thing::WindingKey | Thing::TimerCard | Thing::Leaf(_) => {
                self.furnishing().map(Stand::Near)
            }
        }
    }

    /// Whether it is `other` or a part of the same thing.
    fn is_part_of(&self, other: &Thing) -> bool {
        match (self, other) {
            (Thing::Leaf(_), Thing::Standing(Furnishing::Plant)) => true,
            _ => self == other,
        }
    }
}

/// The room as it looks in one light, without its furnishings and papers.
struct Scene {
    daylight: Daylight,
    lamps: Lamps,
    /// Its parts and what they belong to.
    parts: Vec<(Object, Option<Thing>)>,
    /// The same for sky and land.
    outside: [(Object, Option<Thing>); 3],
    /// The land as far as it was painted then.
    land: Land,
}

/// The room with all that is in it.
struct Furnished {
    /// The revisions of the papers in it.
    papers: Vec<u64>,
    power: Power,
    screen: SheetId,
    desk: DeskLook,
    space: Arc<Space>,
    /// What each of the space's objects belongs to.
    things: Vec<Option<Thing>>,
}

#[derive(Default)]
pub(crate) struct Room {
    /// `None` until the user came in the first time.
    lamps: Option<Lamps>,
    scene: Option<Scene>,
    /// `None` after the light changed.
    furnished: Option<Furnished>,
    /// Those of the computer as it was placed last.
    cables: Option<Cables>,
}

impl Room {
    /// How bright it is in `daylight` with the lamps as they are.
    pub(crate) fn brightness(&self, daylight: Daylight) -> Brightness {
        match self.lamps.unwrap_or_else(|| Lamps::found_in(daylight)) {
            Lamps { ceiling: Lamp::Off, desk: Lamp::Off } if daylight.is_dark() => Brightness::Dark,
            Lamps { ceiling: Lamp::On | Lamp::Off, desk: Lamp::On | Lamp::Off } => Brightness::Lit,
        }
    }

    /// The room in `daylight` and `season` with the `papers` in it, the computer, whose screen shows `screen`, and what goes by
    /// the clock on the `desk`.
    pub(crate) fn space(
        &mut self,
        (daylight, season): (Daylight, Season),
        papers: &[&Papers],
        power: Power,
        screen: Sheet,
        desk: DeskLook,
        cx: &mut App,
    ) -> Arc<Space> {
        let lamps = *self.lamps.get_or_insert_with(|| Lamps::found_in(daylight));
        let land = Land::painted(season, cx);
        let is_lit = |scene: &Scene| (scene.daylight, scene.lamps) == (daylight, lamps) && scene.land.is(&land);
        if !self.scene.as_ref().is_some_and(is_lit) {
            self.light(daylight, lamps, land);
        }
        let revisions: Vec<u64> = papers.iter().map(|papers| papers.revision).collect();
        let is_same = |furnished: &&Furnished| {
            let is_same_screen = furnished.power == power && furnished.screen == screen.id();
            furnished.papers == revisions && is_same_screen && furnished.desk == desk
        };
        if let Some(furnished) = self.furnished.as_ref().filter(is_same) {
            return furnished.space.clone();
        }
        let (monitor, tower) = (desk.placement(Furnishing::Monitor), desk.placement(Furnishing::Tower));
        let cables = match self.cables.take().filter(|cables| cables.connect(monitor, tower)) {
            Some(cables) => cables,
            None => Cables::between(monitor, tower),
        };
        let cables = self.cables.insert(cables).objects().iter().map(|cable| (cable.clone(), None));
        let room = self.scene.iter().flat_map(|scene| scene.parts.iter().cloned());
        let outside = self.scene.iter().flat_map(|scene| scene.outside.iter().cloned());
        let screen_id = screen.id();
        let furnishings = Models::shipped().furnishings(&desk, lamps, power);
        let screen = (screen::object(screen, monitor), Thing::Standing(Furnishing::Monitor));
        let furnishings = furnishings.into_iter().chain([screen]).map(|(object, thing)| (object, Some(thing)));
        let lying = papers.iter().flat_map(|papers| papers.parts.iter().cloned());
        let lying = lying.map(|(object, thing)| (object, Some(thing)));
        let (objects, things): (Vec<Object>, Vec<Option<Thing>>) =
            room.chain(outside).chain(cables).chain(furnishings).chain(lying).unzip();
        let lighting = light::lighting(daylight, lamps, desk.placement(Furnishing::DeskLamp));
        let space = Arc::new(Space::new(objects, lighting));
        self.furnished =
            Some(Furnished { papers: revisions, power, screen: screen_id, desk, space: space.clone(), things });
        space
    }

    /// Makes the room's parts for another light.
    fn light(&mut self, daylight: Daylight, lamps: Lamps, land: Land) {
        // The sky is painted anew only for another light outside, not for the lamps.
        let outside = self
            .scene
            .take()
            .filter(|scene| scene.daylight == daylight && scene.land.is(&land))
            .map(|scene| scene.outside);
        let outside = outside.unwrap_or_else(|| outside::outside(daylight, &land));
        self.scene = Some(Scene { daylight, lamps, parts: Models::shipped().parts(lamps.ceiling), outside, land });
        self.furnished = None;
    }

    /// What a click along `ray` uses: what it meets first, or something close beside that, as the thin and small things
    /// are hard to hit.
    pub(crate) fn thing_at(&self, ray: Ray) -> Option<Thing> {
        /// How far beside (radians), about eight pixels, and in how many directions.
        const BESIDE: f32 = 0.0075;
        const DIRECTIONS: usize = 6;
        self.met(ray).or_else(|| {
            let ahead = ray.direction.try_normalize()?;
            let (right, up) = ahead.any_orthonormal_pair();
            (0..DIRECTIONS).find_map(|index| {
                let (sin, cos) = (index as f32 / DIRECTIONS as f32 * TAU).sin_cos();
                let thing = self.met(Ray { direction: ahead + (right * cos + up * sin) * BESIDE, ..ray })?;
                // What is large is hit as it is.
                thing.is_small().then_some(thing)
            })
        })
    }

    fn met(&self, ray: Ray) -> Option<Thing> {
        let furnished = self.furnished.as_ref()?;
        furnished.things[furnished.space.hit(ray)?.object].clone()
    }

    /// The points `thing` consists of, for what is seen of it; none for a thing that is not there.
    pub(crate) fn points(&self, thing: &Thing) -> Vec<Vec3> {
        self.points_where(|_, other| other.is_part_of(thing))
    }

    fn points_where(&self, counts: impl Fn(&Object, &Thing) -> bool) -> Vec<Vec3> {
        let furnished =
            self.furnished.iter().flat_map(|furnished| furnished.space.objects().iter().zip(&furnished.things));
        let parts = furnished.filter(|(object, thing)| thing.as_ref().is_some_and(|thing| counts(object, thing)));
        let points = |object: &Object| {
            let placement = object.placement;
            let place = |vertex: &Vertex| placement.transform_point3(Vec3::from(vertex.position));
            object.mesh.vertices().iter().map(place).collect::<Vec<_>>()
        };
        parts.flat_map(|(object, _)| points(object)).collect()
    }

    /// The points of `furnishing` with all its parts, without what hangs on the pinboard and the steam over the cup.
    pub(crate) fn points_of(&self, furnishing: Furnishing) -> Vec<Vec3> {
        self.points_where(|object, thing| {
            thing.furnishing() == Some(furnishing)
                && !matches!(thing, Thing::Pinned(_))
                && !matches!(object.material.body, Body::Haze(_))
        })
    }

    /// Presses the light switch.
    pub(crate) fn switch_ceiling_lamp(&mut self) {
        self.lamps = self.lamps.map(|lamps| Lamps { ceiling: lamps.ceiling.switched(), ..lamps });
    }

    pub(crate) fn switch_desk_lamp(&mut self) {
        self.lamps = self.lamps.map(|lamps| Lamps { desk: lamps.desk.switched(), ..lamps });
    }

    /// Lets go of the picture; the lamps stay as they are.
    pub(crate) fn leave(&mut self) {
        self.scene = None;
        self.furnished = None;
        self.cables = None;
    }
}
