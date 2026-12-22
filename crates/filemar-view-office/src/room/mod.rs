//! The room ([`Room`]) in meters, x to the right, y up and z towards the viewer; the wall with the pinboard is at
//! z = 0. Its [`models`] stay the same, the [`light`] comes from the sun and the [`sky`] outside, which follow the
//! time of day, and from the ceiling lamp. Its picture is built again only when one of these changes.

mod light;
mod models;
mod sky;

use crate::model::Daylight;
use gpui::space::{Object, Ray, Space};
use models::Models;
use std::sync::Arc;

/// Where the left wall with the window stands.
pub(crate) const LEFT_WALL: f32 = -2.5;
/// The pinboard's cork inside its frame, and the height of its middle.
pub(crate) const BOARD_WIDTH: f32 = 2.42;
pub(crate) const BOARD_HEIGHT: f32 = 1.1;
pub(crate) const BOARD_MIDDLE: f32 = 1.48;

/// The lamp under the ceiling.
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

/// Something in the room that a click uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Thing {
    LightSwitch,
    Window,
    Pinboard,
}

/// The room as it looks in one light.
struct Scene {
    daylight: Daylight,
    lamp: Lamp,
    space: Arc<Space>,
    /// What each of the space's objects belongs to.
    things: Vec<Option<Thing>>,
}

#[derive(Default)]
pub(crate) struct Room {
    /// `None` until the user came in the first time.
    lamp: Option<Lamp>,
    scene: Option<Scene>,
}

impl Room {
    /// The room in `daylight`.
    pub(crate) fn space(&mut self, daylight: Daylight) -> Arc<Space> {
        let lamp = *self.lamp.get_or_insert_with(|| Lamp::found_in(daylight));
        if let Some(scene) = &self.scene
            && scene.daylight == daylight
            && scene.lamp == lamp
        {
            return scene.space.clone();
        }
        // The sky is painted anew only for another light outside, not for the lamp.
        let sky = match &self.scene {
            Some(Scene { daylight: seen, space, .. }) if *seen == daylight => space.objects().last().cloned(),
            Some(_) | None => None,
        };
        let sky = sky.unwrap_or_else(|| sky::outside(daylight));
        let mut parts = Models::shipped().parts(lamp);
        parts.push((sky, Some(Thing::Window)));
        let (objects, things): (Vec<Object>, Vec<Option<Thing>>) = parts.into_iter().unzip();
        let space = Arc::new(Space::new(objects, light::lighting(daylight, lamp)));
        self.scene = Some(Scene { daylight, lamp, space: space.clone(), things });
        space
    }

    /// What `ray` meets first, if a click uses it.
    pub(crate) fn thing_at(&self, ray: Ray) -> Option<Thing> {
        let scene = self.scene.as_ref()?;
        scene.things[scene.space.hit(ray)?.object]
    }

    /// Presses the light switch.
    pub(crate) fn switch_lamp(&mut self) {
        self.lamp = self.lamp.map(Lamp::switched);
    }

    /// Lets go of the picture; the lamp stays as it is.
    pub(crate) fn leave(&mut self) {
        self.scene = None;
    }
}
