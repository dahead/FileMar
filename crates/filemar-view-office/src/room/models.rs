//! The room's 3D models ([`Models`]), shipped as one glTF file per thing, so that each can be replaced by a better one.
//! What changes with a lamp (the rocker of the switch, the light in it, shade and bulbs) or moves is a model of its own.

use super::{Lamp, Lamps, Thing};
use crate::board::linear;
use crate::computer::Power;
use crate::desk::{BASKET, DeskLook, PLANT, PlantPart, TIMER, tear_calendar_placement};
use crate::model::DeskThing;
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

/// The lamp on the desk: where it stands, how far (radians) it is turned, and the color of its lit bulb.
const DESK_LAMP: Vec3 = Vec3::new(1.33, 0.74, 0.24);
const DESK_LAMP_TURN: f32 = 0.3;
const DESK_BULB_ON: Rgba = hex(0xFFF0C4);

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
    /// Cup, coffee and glasses, each around its own foot.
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
            let lamp = Affine3A::from_rotation_translation(Quat::from_rotation_y(DESK_LAMP_TURN), DESK_LAMP);
            let plant = Affine3A::from_translation(PLANT);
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
                cup: read(include_bytes!("../../models/cup.glb")),
                coffee: read(include_bytes!("../../models/coffee.glb")),
                glasses: read(include_bytes!("../../models/glasses.glb")),
                tear_calendar: placed(include_bytes!("../../models/tear_calendar.glb"), tear_calendar_placement()),
                desk_lamp: placed(include_bytes!("../../models/desk_lamp.glb"), lamp),
                desk_lamp_bulb: placed(include_bytes!("../../models/desk_lamp_bulb.glb"), lamp),
                plant_pot: placed(include_bytes!("../../models/plant_pot.glb"), plant),
                plant_leaves: placed(include_bytes!("../../models/plant_leaves.glb"), plant),
                basket: placed(include_bytes!("../../models/basket.glb"), Affine3A::from_translation(BASKET)),
                crumpled_paper: read(include_bytes!("../../models/crumpled_paper.glb")),
                monitor_light: read(include_bytes!("../../models/monitor_light.glb")),
                tower_light: read(include_bytes!("../../models/tower_light.glb")),
            }
        });
        &SHIPPED
    }

    /// The things on the desk and in the basket that change.
    pub(super) fn on_desk(&self, desk: &DeskLook) -> Vec<(Object, Thing)> {
        /// Where the winding key lies as seen from the timer, and how far (radians) it is turned.
        const KEY: Vec3 = Vec3::new(0.085, 0.0, 0.055);
        const KEY_TURN: f32 = 0.5;
        let stands = Affine3A::from_translation(TIMER);
        let key = Affine3A::from_rotation_translation(Quat::from_rotation_y(KEY_TURN), TIMER + KEY);
        let turned = stands * Affine3A::from_quat(desk.dial().turn());
        let cup_stands = desk.cup().placement();
        let cup = self.cup.iter().map(move |o| o.moved(cup_stands));
        let coffee = desk.cup().surface().into_iter().flat_map(|at| self.coffee.iter().map(move |o| o.moved(at)));
        let glasses = desk.glasses().into_iter().flat_map(|at| self.glasses.iter().map(move |o| o.moved(at)));
        let leaves = self.plant_leaves.iter().zip(desk.sway().leaves()).map(|(leaf, (id, bent))| {
            let leaf = Object { placement: leaf.placement * bent, ..leaf.clone() };
            (leaf, Thing::Plant(PlantPart::Leaf(id)))
        });
        let papers = desk.papers().placed().flat_map(|(color, at)| {
            self.crumpled_paper.iter().map(move |o| {
                let mut paper = o.moved(at);
                paper.material.color = color;
                paper
            })
        });
        let timer = self.timer_lower.iter().map(|o| (o.moved(stands), Thing::Timer));
        timer
            .chain(self.timer_upper.iter().map(|o| (o.moved(turned), Thing::Timer)))
            .chain(self.winding_key.iter().map(|o| (o.moved(key), Thing::WindingKey)))
            .chain(desk.glass().map(|o| (o, Thing::OnDesk(DeskThing::Water))))
            .chain(cup.chain(coffee).chain(desk.steam()).map(|o| (o, Thing::OnDesk(DeskThing::Cup))))
            .chain(glasses.map(|o| (o, Thing::OnDesk(DeskThing::Glasses))))
            .chain(leaves)
            .chain(papers.map(|o| (o, Thing::Basket)))
            .chain([
                (desk.card(), Thing::TimerCard),
                (desk.display(), Thing::Radio),
                (desk.calendar_leaf(), Thing::TearCalendar),
            ])
            .collect()
    }

    /// Every object of the room while the lamps are as in `lamps` and the computer `power`, with the thing it belongs to.
    pub(super) fn parts(&self, lamps: Lamps, power: Power) -> Vec<(Object, Option<Thing>)> {
        let lamp = lamps.ceiling;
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
            (&self.tear_calendar, Some(Thing::TearCalendar)),
            (&self.desk_lamp, Some(Thing::DeskLamp)),
            (&self.plant_pot, Some(Thing::Plant(PlantPart::Pot))),
            (&self.basket, Some(Thing::Basket)),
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
        let desk_bulb = self.desk_lamp_bulb.iter().map(|o| {
            let bulb = match lamps.desk {
                Lamp::On => shining(o, DESK_BULB_ON),
                Lamp::Off => o.clone(),
            };
            (bulb, Some(Thing::DeskLamp))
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
        still.chain(monitor).chain(tower).chain(shade).chain(bulb).chain(desk_bulb).chain(rocker).chain(light).collect()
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
