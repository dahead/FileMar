//! The room's 3D models ([`Models`]), shipped as one glTF file per thing, so that each can be replaced by a better one.
//! What changes with the lamp (the rocker of the switch, the light in it, shade and bulb) is a model of its own.

use super::{Lamp, Thing};
use crate::board::linear;
use crate::computer::Power;
use crate::desk::{DeskLook, TIMER};
use filemar_ui_base::color::hex;
use gpui::Rgba;
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{LinearRgb, Object};
use std::sync::LazyLock;

/// Where the light switch's rocker sits, and how far (radians) it is tipped to either side.
const ROCKER: Vec3 = Vec3::new(1.78, 1.12, 0.012);
const ROCKER_TIP: f32 = 0.16;

/// The light the lamp's parts give off themselves.
const SHADE_GLOW: LinearRgb = LinearRgb::WHITE;
const BULB_OFF: Vec3 = Vec3::new(0.27, 0.25, 0.2);

/// The small lights of monitor and tower.
const MONITOR_ON: Rgba = hex(0x57E08A);
const MONITOR_OFF: Rgba = hex(0xFF8A2A);
const TOWER_ON: Rgba = hex(0x7FD0FF);
const TOWER_OFF: Rgba = hex(0x26303A);

pub(super) struct Models {
    room: Vec<Object>,
    window: Vec<Object>,
    desk: Vec<Object>,
    pinboard: Vec<Object>,
    shade: Vec<Object>,
    bulb: Vec<Object>,
    rocker: Vec<Object>,
    switch_light: Vec<Object>,
    /// The things of the computer on the desk.
    computer: [Vec<Object>; 3],
    tower: Vec<Object>,
    radio: Vec<Object>,
    /// The timer's halves and its winding key, each around the middle of its own foot.
    timer_lower: Vec<Object>,
    timer_upper: Vec<Object>,
    winding_key: Vec<Object>,
    monitor_light: Vec<Object>,
    tower_light: Vec<Object>,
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
                computer: [
                    read(include_bytes!("../../models/monitor.glb")),
                    read(include_bytes!("../../models/keyboard.glb")),
                    read(include_bytes!("../../models/mouse.glb")),
                ],
                tower: read(include_bytes!("../../models/tower.glb")),
                radio: read(include_bytes!("../../models/radio.glb")),
                timer_lower: read(include_bytes!("../../models/timer_lower.glb")),
                timer_upper: read(include_bytes!("../../models/timer_upper.glb")),
                winding_key: read(include_bytes!("../../models/winding_key.glb")),
                monitor_light: read(include_bytes!("../../models/monitor_light.glb")),
                tower_light: read(include_bytes!("../../models/tower_light.glb")),
            }
        });
        &SHIPPED
    }

    /// The things on the desk that go by the clock.
    pub(super) fn on_desk(&self, desk: DeskLook) -> Vec<(Object, Thing)> {
        /// Where the winding key lies as seen from the timer, and how far (radians) it is turned.
        const KEY: Vec3 = Vec3::new(0.085, 0.0, 0.055);
        const KEY_TURN: f32 = 0.5;
        let stands = Affine3A::from_translation(TIMER);
        let key = Affine3A::from_rotation_translation(Quat::from_rotation_y(KEY_TURN), TIMER + KEY);
        let turned = stands * Affine3A::from_quat(desk.dial().turn());
        let timer = self.timer_lower.iter().map(|o| (o.moved(stands), Thing::Timer));
        timer
            .chain(self.timer_upper.iter().map(|o| (o.moved(turned), Thing::Timer)))
            .chain(self.winding_key.iter().map(|o| (o.moved(key), Thing::WindingKey)))
            .chain(desk.glass().map(|o| (o, Thing::Water)))
            .chain([(desk.card(), Thing::TimerCard), (desk.display(), Thing::Radio)])
            .collect()
    }

    /// Every object of the room while the lamp is `lamp` and the computer `power`, with the thing it belongs to.
    pub(super) fn parts(&self, lamp: Lamp, power: Power) -> Vec<(Object, Option<Thing>)> {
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
            (&self.tower, Some(Thing::Tower)),
            (&self.radio, Some(Thing::Radio)),
        ];
        let computer = self.computer.iter().map(|objects| (objects, Some(Thing::Computer)));
        let still = still
            .into_iter()
            .chain(computer)
            .flat_map(|(objects, thing)| objects.iter().map(move |o| (o.clone(), thing.clone())));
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
        let (monitor, tower) = match power {
            Power::On => (MONITOR_ON, TOWER_ON),
            Power::Off => (MONITOR_OFF, TOWER_OFF),
        };
        let monitor = self.monitor_light.iter().map(move |o| (shining(o, monitor), Some(Thing::Computer)));
        let tower = self.tower_light.iter().map(move |o| (shining(o, tower), Some(Thing::Tower)));
        still.chain(monitor).chain(tower).chain(shade).chain(bulb).chain(rocker).chain(light).collect()
    }
}

/// `object` giving off light of `color`, whatever its own is.
fn shining(object: &Object, color: Rgba) -> Object {
    let mut object = object.clone();
    object.material.color = linear(color);
    object.material.glow = linear(color);
    object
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
