//! The room's 3D models ([`Models`]), shipped as one glTF file per thing, so that each can be replaced by a better one.
//! What changes with a lamp (the rocker of the switch, the light in it, shade and bulbs) or moves is a model of its own.

use super::{Lamp, Lamps, Thing};
use crate::board::linear;
use crate::computer::Power;
use crate::desk::{DeskLook, from_home};
use crate::model::Furnishing;
use filemar_ui_base::color::hex;
use gpui::Rgba;
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{LinearRgb, Object};
use std::sync::LazyLock;

/// Where the light switch's rocker sits, and how far (radians) it is tipped to either side.
const ROCKER: Vec3 = Vec3::new(1.78, 1.12, 0.012);
const ROCKER_TIP: f32 = 0.16;

/// The window is so much higher than it was made, where its sill and the wall below it had the same upper side: two
/// surfaces in the same place flicker.
const WINDOW_LIFT: Vec3 = Vec3::new(0.0, 0.002, 0.0);

/// The light the lamp's parts give off themselves.
const SHADE_GLOW: LinearRgb = LinearRgb::WHITE;
const BULB_OFF: Vec3 = Vec3::new(0.27, 0.25, 0.2);

/// Where in the room the models of radio and pinboard were made, and how wide the pinboard hangs of what its model is.
const RADIO_MADE: Vec3 = Vec3::new(0.7, 0.74, 0.28);
const PINBOARD_MADE: Vec3 = Vec3::new(0.0, 1.48, 0.0);
const PINBOARD_WIDTH: f32 = 0.76;

/// The lamp on the desk: how far (radians) its model is turned, and the color of its lit bulb.
const DESK_LAMP_TURN: f32 = 0.3;
const DESK_BULB_ON: Rgba = hex(0xFFF0C4);

/// The small lights of monitor and tower.
const MONITOR_ON: Rgba = hex(0x57E08A);
const MONITOR_OFF: Rgba = hex(0xFF8A2A);
const TOWER_ON: Rgba = hex(0x7FD0FF);
const TOWER_OFF: Rgba = hex(0x26303A);

/// The room itself is in its place, every furnishing around the middle of its own foot (the pinboard around its middle).
pub(super) struct Models {
    room: Vec<Object>,
    window: Vec<Object>,
    desk: Vec<Object>,
    pinboard: Vec<Object>,
    shade: Vec<Object>,
    bulb: Vec<Object>,
    rocker: Vec<Object>,
    switch_light: Vec<Object>,
    monitor: Vec<Object>,
    keyboard: Vec<Object>,
    mouse: Vec<Object>,
    tower: Vec<Object>,
    /// Its case; tape and label are made where they change.
    tape_measure: Vec<Object>,
    radio: Vec<Object>,
    timer_lower: Vec<Object>,
    timer_upper: Vec<Object>,
    winding_key: Vec<Object>,
    cup: Vec<Object>,
    coffee: Vec<Object>,
    glasses: Vec<Object>,
    tear_calendar: Vec<Object>,
    desk_lamp: Vec<Object>,
    desk_lamp_bulb: Vec<Object>,
    plant_pot: Vec<Object>,
    /// Each leaf is an object around its own foot.
    plant_leaves: Vec<Object>,
    basket: Vec<Object>,
    /// Around its middle and white: its place and color are those of what was thrown away.
    crumpled_paper: Vec<Object>,
    monitor_light: Vec<Object>,
    tower_light: Vec<Object>,
}

impl Models {
    /// The models that come with filemar, read once.
    pub(super) fn shipped() -> &'static Models {
        // Process-wide: the meshes and pictures are the same in every tab, and so they are on the graphics card once.
        static SHIPPED: LazyLock<Models> = LazyLock::new(|| {
            let read = |glb: &[u8]| gpui_gltf::load(glb).expect("the models that come with filemar can be shown");
            let placed = |glb: &[u8], placement: Affine3A| -> Vec<Object> {
                read(glb).iter().map(|object| object.moved(placement)).collect()
            };
            let lamp = Affine3A::from_rotation_y(DESK_LAMP_TURN);
            let pinboard =
                Affine3A::from_scale(Vec3::new(PINBOARD_WIDTH, 1.0, 1.0)) * Affine3A::from_translation(-PINBOARD_MADE);
            // Made where they are in a new office.
            let around = |glb: &[u8], thing: Furnishing| placed(glb, from_home(thing));
            Models {
                room: read(include_bytes!("../../models/room.glb")),
                window: placed(include_bytes!("../../models/window.glb"), Affine3A::from_translation(WINDOW_LIFT)),
                desk: read(include_bytes!("../../models/desk.glb")),
                pinboard: placed(include_bytes!("../../models/pinboard.glb"), pinboard),
                shade: read(include_bytes!("../../models/lamp_shade.glb")),
                bulb: read(include_bytes!("../../models/lamp_bulb.glb")),
                rocker: read(include_bytes!("../../models/switch_rocker.glb")),
                switch_light: read(include_bytes!("../../models/switch_light.glb")),
                monitor: around(include_bytes!("../../models/monitor.glb"), Furnishing::Monitor),
                keyboard: around(include_bytes!("../../models/keyboard.glb"), Furnishing::Keyboard),
                mouse: around(include_bytes!("../../models/mouse.glb"), Furnishing::Mouse),
                tape_measure: read(include_bytes!("../../models/tape_measure.glb")),
                tower: around(include_bytes!("../../models/tower.glb"), Furnishing::Tower),
                radio: placed(include_bytes!("../../models/radio.glb"), Affine3A::from_translation(-RADIO_MADE)),
                timer_lower: read(include_bytes!("../../models/timer_lower.glb")),
                timer_upper: read(include_bytes!("../../models/timer_upper.glb")),
                winding_key: read(include_bytes!("../../models/winding_key.glb")),
                cup: read(include_bytes!("../../models/cup.glb")),
                coffee: read(include_bytes!("../../models/coffee.glb")),
                glasses: read(include_bytes!("../../models/glasses.glb")),
                tear_calendar: read(include_bytes!("../../models/tear_calendar.glb")),
                desk_lamp: placed(include_bytes!("../../models/desk_lamp.glb"), lamp),
                desk_lamp_bulb: placed(include_bytes!("../../models/desk_lamp_bulb.glb"), lamp),
                plant_pot: read(include_bytes!("../../models/plant_pot.glb")),
                plant_leaves: read(include_bytes!("../../models/plant_leaves.glb")),
                basket: read(include_bytes!("../../models/basket.glb")),
                crumpled_paper: read(include_bytes!("../../models/crumpled_paper.glb")),
                monitor_light: around(include_bytes!("../../models/monitor_light.glb"), Furnishing::Monitor),
                tower_light: around(include_bytes!("../../models/tower_light.glb"), Furnishing::Tower),
            }
        });
        &SHIPPED
    }

    /// The furnishings as they stand and look, with the desk lamp as in `lamps` and the computer `power`.
    pub(super) fn furnishings(&self, desk: &DeskLook, lamps: Lamps, power: Power) -> Vec<(Object, Thing)> {
        /// Where the winding key lies as seen from the timer, and how far (radians) it is turned.
        const KEY: Vec3 = Vec3::new(0.085, 0.0, 0.055);
        const KEY_TURN: f32 = 0.5;
        let mut parts: Vec<(Object, Thing)> = Vec::new();
        let mut put = |objects: &[Object], placement: Affine3A, thing: Thing| {
            parts.extend(objects.iter().map(|object| (object.moved(placement), thing.clone())));
        };
        let still = [
            (&self.monitor, Furnishing::Monitor),
            (&self.keyboard, Furnishing::Keyboard),
            (&self.mouse, Furnishing::Mouse),
            (&self.timer_lower, Furnishing::Timer),
            (&self.radio, Furnishing::Radio),
            (&self.desk_lamp, Furnishing::DeskLamp),
            (&self.plant_pot, Furnishing::Plant),
            (&self.tape_measure, Furnishing::TapeMeasure),
            (&self.tower, Furnishing::Tower),
            (&self.basket, Furnishing::Basket),
            (&self.pinboard, Furnishing::Pinboard),
        ];
        for (objects, thing) in still {
            put(objects, desk.placement(thing), Thing::Standing(thing));
        }
        let (monitor, tower) = match power {
            Power::On => (MONITOR_ON, TOWER_ON),
            Power::Off => (MONITOR_OFF, TOWER_OFF),
        };
        let lit = |objects: &[Object], color: Rgba| objects.iter().map(|o| shining(o, color)).collect::<Vec<_>>();
        let bulb = match lamps.desk {
            Lamp::On => lit(&self.desk_lamp_bulb, DESK_BULB_ON),
            Lamp::Off => self.desk_lamp_bulb.clone(),
        };
        let lights = [
            (lit(&self.monitor_light, monitor), Furnishing::Monitor),
            (lit(&self.tower_light, tower), Furnishing::Tower),
            (bulb, Furnishing::DeskLamp),
        ];
        for (objects, thing) in lights {
            put(&objects, desk.placement(thing), Thing::Standing(thing));
        }
        let timer = desk.placement(Furnishing::Timer);
        let key = timer * Affine3A::from_rotation_translation(Quat::from_rotation_y(KEY_TURN), KEY);
        put(&self.timer_upper, timer * Affine3A::from_quat(desk.dial().turn()), Thing::Standing(Furnishing::Timer));
        put(&self.winding_key, key, Thing::WindingKey);
        put(&self.tear_calendar, desk.tear_calendar(), Thing::Standing(Furnishing::TearCalendar));
        put(&self.cup, desk.cup().placement(), Thing::Standing(Furnishing::Cup));
        if let Some(surface) = desk.cup().surface() {
            put(&self.coffee, surface, Thing::Standing(Furnishing::Cup));
        }
        if let Some(lie) = desk.glasses() {
            put(&self.glasses, lie, Thing::Standing(Furnishing::Glasses));
        }
        let plant = desk.placement(Furnishing::Plant);
        for (leaf, (id, bent)) in self.plant_leaves.iter().zip(desk.sway().leaves()) {
            put(&[Object { placement: leaf.placement * bent, ..leaf.clone() }], plant, Thing::Leaf(id));
        }
        for (color, at) in desk.papers() {
            let mut paper = self.crumpled_paper.clone();
            paper.iter_mut().for_each(|object| object.material.color = color);
            put(&paper, at, Thing::Standing(Furnishing::Basket));
        }
        let mut show = |objects: &[Object], thing: Thing| put(objects, Affine3A::IDENTITY, thing);
        show(&desk.glass(), Thing::Standing(Furnishing::Water));
        show(desk.steam().as_slice(), Thing::Standing(Furnishing::Cup));
        show(&desk.sticky_pad(), Thing::Standing(Furnishing::StickyPad));
        show(&desk.tape(), Thing::Standing(Furnishing::TapeMeasure));
        show(&[desk.card()], Thing::TimerCard);
        show(&[desk.display()], Thing::Standing(Furnishing::Radio));
        show(&desk.wall_clock(), Thing::Standing(Furnishing::WallClock));
        show(&[desk.calendar_leaf()], Thing::Standing(Furnishing::TearCalendar));
        parts
    }

    /// Every object of the room itself while the lamp under the ceiling is as in `lamp`, with the thing it belongs to.
    pub(super) fn parts(&self, lamp: Lamp) -> Vec<(Object, Option<Thing>)> {
        let tip = match lamp {
            Lamp::On => ROCKER_TIP,
            Lamp::Off => -ROCKER_TIP,
        };
        let pressed = Affine3A::from_translation(ROCKER) * Affine3A::from_rotation_x(tip);
        let still = [(&self.room, None), (&self.window, Some(Thing::Window)), (&self.desk, Some(Thing::Table))];
        let still = still
            .into_iter()
            .flat_map(|(objects, thing)| objects.iter().map(move |object| (object.clone(), thing.clone())));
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
