//! The computer's [`Cables`]: from the monitor over the back edge of the table to the tower and to the socket on the
//! wall, and from the tower to the socket. They follow monitor and tower when these are placed elsewhere.

use super::screen::{screen_front, screen_middle};
use crate::board::{block, linear, turned_mesh};
use crate::desk::TABLE;
use filemar_ui_base::color::hex;
use gpui::Rgba;
use gpui::space::glam::{Affine3A, Quat, Vec3};
use gpui::space::{Material, Mesh, Object, Vertex};
use std::f32::consts::{FRAC_PI_2, TAU};

const BLACK: Rgba = hex(0x1B1D21);
const WHITE: Rgba = hex(0xE6E4DE);
const ROUGHNESS: f32 = 0.55;

/// Half the thickness of a cable.
const RADIUS: f32 = 0.0032;
/// Where the plate with the sockets is on the wall, and how large it is.
const PLATE: Vec3 = Vec3::new(-0.98, 0.3, 0.005);
const PLATE_SIZE: Vec3 = Vec3::new(0.152, 0.081, 0.01);
/// How far beside the middle of the plate each of its sockets is.
const SOCKET_ASIDE: f32 = 0.036;

/// One of the two sockets.
#[derive(Clone, Copy, Debug)]
enum Socket {
    Left,
    Right,
}

impl Socket {
    fn place(self) -> Vec3 {
        let aside = match self {
            Socket::Left => -SOCKET_ASIDE,
            Socket::Right => SOCKET_ASIDE,
        };
        PLATE + Vec3::new(aside, 0.0, PLATE_SIZE.z / 2.0)
    }

    /// The plug in it.
    fn plug(self) -> Object {
        /// The outline from the wall to the cable: radius and height in meters. A point given twice makes an edge.
        const OUTLINE: [(f32, f32); 7] =
            [(0.019, 0.0), (0.019, 0.022), (0.019, 0.022), (0.012, 0.03), (0.006, 0.042), (0.006, 0.042), (0.0, 0.042)];
        const SIDES: usize = 20;
        Object {
            mesh: turned_mesh(&OUTLINE, SIDES),
            material: rubber(),
            placement: Affine3A::from_rotation_translation(Quat::from_rotation_x(FRAC_PI_2), self.place()),
        }
    }

    /// The last bends of a cable that ends in it, from below.
    fn approach(self) -> [Vec3; 3] {
        let place = self.place();
        [place + Vec3::new(0.0, -0.14, 0.07), place + Vec3::new(0.0, 0.0, 0.09), place + Vec3::Z * 0.035]
    }
}

fn rubber() -> Material {
    Material { roughness: ROUGHNESS, ..Material::matte(linear(BLACK)) }
}

pub(super) struct Cables {
    /// Where monitor and tower are that they connect.
    monitor: Affine3A,
    tower: Affine3A,
    objects: Vec<Object>,
}

impl Cables {
    pub(super) fn between(monitor: Affine3A, tower: Affine3A) -> Cables {
        /// How far to the right in the monitor's back each cable is.
        const PICTURE: f32 = 0.014;
        const POWER: f32 = -0.014;
        let to_tower = {
            let [plugged, out] = tower_back(tower, 0.17);
            let start = down_from_monitor(monitor, PICTURE);
            let sag = (start[start.len() - 1] + out) / 2.0;
            start.into_iter().chain([sag.with_y(0.24).with_z(sag.z.min(0.09)), out, plugged]).collect()
        };
        let to_wall = {
            let start = down_from_monitor(monitor, POWER);
            let end = Socket::Left.approach();
            let sag = (start[start.len() - 1] + end[0]) / 2.0;
            start.into_iter().chain([sag.with_y(0.13).with_z(0.04)]).chain(end).collect()
        };
        let from_tower = {
            /// The height of a cable that lies on the floor.
            const FLOOR: f32 = RADIUS;
            let [plugged, out] = tower_back(tower, 0.39);
            let end = Socket::Right.approach();
            let lies = [out.with_y(FLOOR), (out.lerp(end[0], 0.6)).with_y(FLOOR)];
            [plugged, out].into_iter().chain(lies).chain(end).collect()
        };
        let lines: [Vec<Vec3>; 3] = [to_tower, to_wall, from_tower];
        let cable = |bends: Vec<Vec3>| Object { mesh: tube(&bends), material: rubber(), placement: Affine3A::IDENTITY };
        let plate = block(PLATE, PLATE_SIZE, WHITE, ROUGHNESS);
        let plugs = [Socket::Left, Socket::Right].map(Socket::plug);
        let objects = lines.into_iter().map(cable).chain(plugs).chain([plate]).collect();
        Cables { monitor, tower, objects }
    }

    /// Whether they lead to a monitor and a tower that are there.
    pub(super) fn connect(&self, monitor: Affine3A, tower: Affine3A) -> bool {
        (self.monitor, self.tower) == (monitor, tower)
    }

    pub(super) fn objects(&self) -> &[Object] {
        &self.objects
    }
}

/// The bends of a cable from the back of `monitor`, `aside` to the right there, over the table and down behind it.
fn down_from_monitor(monitor: Affine3A, aside: f32) -> [Vec3; 6] {
    /// How far behind the screen it is plugged in, behind the foot's neck, and how high over the table.
    const BEHIND: f32 = 0.115;
    const PLUGGED: f32 = 0.215;
    /// How close to the wall it goes over the edge of the table, which is a little further off.
    const EDGE: f32 = 0.012;
    let back = -screen_front(monitor);
    let right = back.cross(Vec3::Y).normalize() * -1.0;
    let plugged = (screen_middle(monitor) + back * BEHIND + right * aside).with_y(TABLE + PLUGGED);
    let lies = (plugged + back * 0.04).with_y(TABLE + RADIUS);
    let lies = lies.with_z(lies.z.max(0.08));
    // Beside each other also where they go down.
    let over = Vec3::new(lies.x + back.x * 0.1 + aside, TABLE + RADIUS, EDGE);
    [
        plugged,
        plugged + back * 0.02 - Vec3::Y * 0.12,
        lies,
        over.with_z(0.06),
        over + Vec3::Y * 0.011,
        over - Vec3::Y * 0.16,
    ]
}

/// Where a cable is plugged into the back of `tower` at this `height`, and a place straight behind it.
fn tower_back(tower: Affine3A, height: f32) -> [Vec3; 2] {
    /// How far (radians) the model is turned, and how far behind its middle its back is.
    const TURN: f32 = 0.122;
    const BEHIND: f32 = 0.214;
    const OUT: f32 = 0.07;
    let back = Quat::from_rotation_y(TURN) * Vec3::NEG_Z;
    [BEHIND, BEHIND + OUT].map(|behind| tower.transform_point3(back * behind + Vec3::Y * height))
}

/// A tube that begins at the first of `bends`, ends at the last one, and bends softly towards each one between them.
fn tube(bends: &[Vec3]) -> Mesh {
    const SIDES: usize = 8;
    let line = soft_line(bends);
    let mut vertices = Vec::new();
    // Carried along the line, so that the tube is not twisted.
    let mut across = Vec3::ZERO;
    for (index, &middle) in line.iter().enumerate() {
        let (before, after) = (line[index.saturating_sub(1)], line[(index + 1).min(line.len() - 1)]);
        let ahead = (after - before).normalize_or(Vec3::Y);
        across = (across - ahead * across.dot(ahead)).try_normalize().unwrap_or_else(|| ahead.any_orthonormal_vector());
        let up = ahead.cross(across);
        for side in 0..=SIDES {
            let turn = side as f32 / SIDES as f32;
            let (sin, cos) = (turn * TAU).sin_cos();
            let out = across * cos + up * sin;
            vertices.push(Vertex {
                position: (middle + out * RADIUS).to_array(),
                normal: out.to_array(),
                uv: [turn, index as f32 / line.len() as f32],
            });
        }
    }
    let round = SIDES as u32 + 1;
    let mut indices = Vec::new();
    for ring in 0..line.len() as u32 - 1 {
        for side in 0..SIDES as u32 {
            let here = ring * round + side;
            let next = here + round;
            indices.extend([here, here + 1, next + 1, here, next + 1, next]);
        }
    }
    Mesh::new(vertices, indices).expect("the tube has all its corners")
}

/// The points of a line without corners. Between the middles of the straight ways from bend to bend it follows a parabola,
/// so it never leaves their inner side.
fn soft_line(bends: &[Vec3]) -> Vec<Vec3> {
    const STEPS: usize = 8;
    let (Some(&first), Some(&last)) = (bends.first(), bends.last()) else { return Vec::new() };
    let mut line = vec![first];
    for around in bends.windows(3) {
        let (from, to) = ((around[0] + around[1]) / 2.0, (around[1] + around[2]) / 2.0);
        line.extend((0..=STEPS).map(|step| {
            let part = step as f32 / STEPS as f32;
            from.lerp(around[1], part).lerp(around[1].lerp(to, part), part)
        }));
    }
    line.push(last);
    // Where two bends meet, the end of one is the start of the next.
    line.dedup_by(|next, before| next.distance(*before) < f32::EPSILON);
    line
}
