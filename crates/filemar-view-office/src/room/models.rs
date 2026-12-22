//! The room's 3D models ([`Models`]), shipped as one glTF file per thing, so that each can be replaced by a better one.
//! What changes with the lamp (the rocker of the switch, the light in it, shade and bulb) is a model of its own.

use super::{Lamp, Thing};
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{LinearRgb, Object};
use std::sync::LazyLock;

/// Where the light switch's rocker sits, and how far (radians) it is tipped to either side.
const ROCKER: Vec3 = Vec3::new(1.78, 1.12, 0.012);
const ROCKER_TIP: f32 = 0.16;

/// The light the lamp's parts give off themselves.
const SHADE_GLOW: LinearRgb = LinearRgb::WHITE;
const BULB_OFF: Vec3 = Vec3::new(0.27, 0.25, 0.2);

pub(super) struct Models {
    room: Vec<Object>,
    window: Vec<Object>,
    desk: Vec<Object>,
    pinboard: Vec<Object>,
    shade: Vec<Object>,
    bulb: Vec<Object>,
    rocker: Vec<Object>,
    switch_light: Vec<Object>,
}

impl Models {
    /// The models that come with filemar, read once.
    pub(super) fn shipped() -> &'static Models {
        // Process-wide: the meshes and pictures are the same in every tab, and so they are on the graphics card once.
        static SHIPPED: LazyLock<Models> = LazyLock::new(|| {
            let read = |glb: &[u8]| gpui_gltf::load(glb).expect("the models that come with filemar can be shown");
            Models {
                room: read(include_bytes!("../../models/room.glb")),
                window: read(include_bytes!("../../models/window.glb")),
                desk: read(include_bytes!("../../models/desk.glb")),
                pinboard: read(include_bytes!("../../models/pinboard.glb")),
                shade: read(include_bytes!("../../models/lamp_shade.glb")),
                bulb: read(include_bytes!("../../models/lamp_bulb.glb")),
                rocker: read(include_bytes!("../../models/switch_rocker.glb")),
                switch_light: read(include_bytes!("../../models/switch_light.glb")),
            }
        });
        &SHIPPED
    }

    /// Every object of the room while the lamp is `lamp`, with the thing it belongs to.
    pub(super) fn parts(&self, lamp: Lamp) -> Vec<(Object, Option<Thing>)> {
        let tip = match lamp {
            Lamp::On => ROCKER_TIP,
            Lamp::Off => -ROCKER_TIP,
        };
        let pressed = Affine3A::from_translation(ROCKER) * Affine3A::from_rotation_x(tip);
        let still = [
            (&self.room, None),
            (&self.window, Some(Thing::Window)),
            (&self.desk, None),
            (&self.pinboard, Some(Thing::Pinboard)),
        ];
        let still =
            still.into_iter().flat_map(|(objects, thing)| objects.iter().map(move |o| (o.clone(), thing.clone())));
        let shade = self.shade.iter().map(|o| (glowing(o, lamp, Lamp::On, SHADE_GLOW), None));
        let bulb = self.bulb.iter().map(|o| {
            let mut bulb = glowing(o, lamp, Lamp::On, LinearRgb::WHITE.times(2.0));
            if lamp == Lamp::Off {
                bulb.material.color = LinearRgb::new(BULB_OFF.x, BULB_OFF.y, BULB_OFF.z);
            }
            (bulb, None)
        });
        let rocker = self.rocker.iter().map(|o| (o.moved(pressed), Some(Thing::LightSwitch)));
        // So that one finds the switch in the dark.
        let light =
            self.switch_light.iter().map(|o| (glowing(o, lamp, Lamp::Off, LinearRgb::WHITE), Some(Thing::LightSwitch)));
        still.chain(shade).chain(bulb).chain(rocker).chain(light).collect()
    }
}

/// `object` giving off light of its own color, `strength` times as strong, while the lamp is as in `glows_when`.
fn glowing(object: &Object, lamp: Lamp, glows_when: Lamp, strength: LinearRgb) -> Object {
    let mut object = object.clone();
    if lamp == glows_when {
        let light = object.material.color.to_vec3() * strength.to_vec3();
        object.material.glow = LinearRgb::new(light.x, light.y, light.z);
    }
    object
}
