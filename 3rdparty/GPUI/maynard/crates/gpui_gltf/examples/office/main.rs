//! A desk, a cork board and a cup in a room, to judge how GPUI's spaces look and how fast they are,
//! and a monitor and a note with elements on them, to judge how these can be used.
//!
//! The mouse turns the head a little, the wheel walks forward and back, the left and right arrow
//! keys change the time of day, and the space bar draws every frame anew and shows how many there
//! are per second.

mod elements;

use std::{error::Error, sync::Arc, time::Instant};

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, KeyDownEvent, MouseMoveEvent, ScrollEvent, Window,
    WindowBounds, WindowOptions, div,
    prelude::*,
    px, rgb, size,
    space::{
        Camera, Lighting, LinearRgb, Material, Mesh, MeshError, Object, Panel, Picture, Sheet,
        Space, Sun, Surroundings, Vertex,
        glam::{Affine3A, Vec2, Vec3},
        space_view,
    },
};

use elements::{Note, Screen};

/// The room's walls in meters; the cork board hangs on the wall at z = 0.
const LEFT: f32 = -2.5;
const RIGHT: f32 = 3.5;
const BACK: f32 = 4.6;
const CEILING: f32 = 2.65;
const WALL: f32 = 0.22;
/// The window in the left wall: from its lower front corner to its upper back one, as (z, y).
const WINDOW_FROM: Vec2 = Vec2::new(0.55, 0.95);
const WINDOW_TO: Vec2 = Vec2::new(1.85, 2.2);
const WINDOW_BAR: f32 = 0.055;
/// Where the cup stands on the desk.
const CUP: Vec3 = Vec3::new(-0.13, 0.74, 0.4);
/// Where the monitor's foot stands on the desk.
const MONITOR: Vec3 = Vec3::new(0.42, 0.74, 0.3);
/// The middle of the note on the board.
const NOTE: Vec3 = Vec3::new(-0.3, 1.32, 0.05);

/// A time between sunrise and sunset, in hours.
#[derive(Clone, Copy, PartialEq)]
struct TimeOfDay(f32);

impl TimeOfDay {
    const FIRST: f32 = 8.;
    const LAST: f32 = 17.;
    const STEP: f32 = 0.25;

    fn later(self, steps: f32) -> Self {
        Self((self.0 + steps * Self::STEP).clamp(Self::FIRST, Self::LAST))
    }

    fn lighting(self) -> Lighting {
        let progress = (self.0 - Self::FIRST) / (Self::LAST - Self::FIRST);
        let height = (progress * std::f32::consts::PI).sin();
        let elevation = (9. + 11. * height).to_radians();
        let towards = Vec3::new(-1., elevation.tan(), 0.75 - 0.5 * progress);
        let warm = Vec3::new(1., 0.62, 0.34).lerp(Vec3::new(1., 0.93, 0.82), height);
        let color =
            |color: Vec3, strength: f32| LinearRgb::new(color.x, color.y, color.z).times(strength);
        let day = 0.45 + 0.55 * height;
        let window = (WINDOW_FROM + WINDOW_TO) / 2.;
        let half = (WINDOW_TO - WINDOW_FROM) / 2.;
        Lighting::new(
            Sun::new(towards, color(warm, 3.), 2. * Sun::REAL_RADIUS),
            Surroundings {
                above: color(Vec3::new(1., 0.97, 0.92), 0.5 * day),
                around: color(Vec3::new(1., 0.93, 0.84), 0.42 * day),
                below: color(Vec3::new(1., 0.82, 0.64), 0.3 * day),
            },
            vec![Panel {
                center: Vec3::new(LEFT, window.y, window.x),
                half_width: Vec3::new(0., 0., -half.x),
                half_height: Vec3::new(0., half.y, 0.),
                light: color(Vec3::new(0.8, 0.91, 1.), 11. * day),
            }],
        )
        .expect("one panel is allowed")
    }
}

/// A box along the axes from one corner to the opposite one.
fn cuboid(from: Vec3, to: Vec3) -> Mesh {
    let (middle, half) = ((from + to) / 2., (to - from) / 2.);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for facing in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let across = Vec3::new(facing.y, facing.z, facing.x);
        let up = facing.cross(across);
        let first = vertices.len() as u32;
        for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            vertices.push(Vertex {
                position: (middle + (facing + across * x + up * y) * half).to_array(),
                normal: facing.to_array(),
                uv: [(x + 1.) / 2., (1. - y) / 2.],
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    }
    Mesh::new(vertices, indices).expect("a box is a valid mesh")
}

fn room() -> Vec<Object> {
    let paint = Material {
        roughness: 0.9,
        ..Material::matte(LinearRgb::new(0.72, 0.64, 0.5))
    };
    let floor = Material {
        roughness: 0.5,
        ..Material::matte(LinearRgb::new(0.36, 0.21, 0.11))
    };
    let white = Material {
        roughness: 0.5,
        ..Material::matte(LinearRgb::new(0.85, 0.83, 0.78))
    };
    let outside = LEFT - WALL;
    let bar = outside + 0.09;
    let middle = (WINDOW_FROM.x + WINDOW_TO.x) / 2.;
    [
        // The wall with the cork board, the one behind the viewer and the right one.
        ([outside, 0., -0.1], [RIGHT, CEILING, 0.], &paint),
        ([outside, 0., BACK], [RIGHT, CEILING, BACK + 0.1], &paint),
        ([RIGHT, 0., -0.1], [RIGHT + 0.1, CEILING, BACK], &paint),
        // The left wall around the window.
        ([outside, 0., 0.], [LEFT, WINDOW_FROM.y, BACK], &paint),
        ([outside, WINDOW_TO.y, 0.], [LEFT, CEILING, BACK], &paint),
        (
            [outside, WINDOW_FROM.y, 0.],
            [LEFT, WINDOW_TO.y, WINDOW_FROM.x],
            &paint,
        ),
        (
            [outside, WINDOW_FROM.y, WINDOW_TO.x],
            [LEFT, WINDOW_TO.y, BACK],
            &paint,
        ),
        // The window's bars, whose shadows fall on the board.
        (
            [bar, WINDOW_FROM.y, middle - WINDOW_BAR / 2.],
            [bar + 0.06, WINDOW_TO.y, middle + WINDOW_BAR / 2.],
            &white,
        ),
        (
            [bar, 1.76, WINDOW_FROM.x],
            [bar + 0.03, 1.785, WINDOW_TO.x],
            &white,
        ),
        (
            [outside, CEILING, -0.1],
            [RIGHT, CEILING + 0.1, BACK],
            &white,
        ),
        ([outside, -0.1, -0.1], [RIGHT, 0., BACK], &floor),
        // The skirting board.
        ([LEFT, 0., 0.], [RIGHT, 0.09, 0.016], &white),
    ]
    .into_iter()
    .map(|(from, to, material)| Object {
        mesh: cuboid(from.into(), to.into()),
        material: material.clone(),
        placement: Affine3A::IDENTITY,
    })
    .collect()
}

/// The monitor around the origin of its foot, facing z.
fn monitor(sheet: Sheet) -> Result<Vec<Object>, MeshError> {
    const WIDTH: f32 = 0.56;
    const RIM: f32 = 0.012;
    let height = WIDTH * (sheet.size().height / sheet.size().width);
    let middle = 0.12 + RIM + height / 2.;
    let plastic = Material {
        roughness: 0.45,
        ..Material::matte(LinearRgb::new(0.03, 0.03, 0.032))
    };
    let part = |from: [f32; 3], to: [f32; 3]| Object {
        mesh: cuboid(from.into(), to.into()),
        material: plastic.clone(),
        placement: Affine3A::IDENTITY,
    };
    let (side, half) = (WIDTH / 2. + RIM, height / 2. + RIM);
    Ok(vec![
        part([-0.13, 0., -0.09], [0.13, 0.012, 0.09]),
        part([-0.025, 0.01, -0.05], [0.025, middle, -0.03]),
        part([-side, middle - half, -0.03], [side, middle + half, 0.]),
        Object {
            mesh: Mesh::rectangle(WIDTH, height)?,
            material: Material {
                picture: Some(Picture::Sheet(sheet)),
                glow: LinearRgb::WHITE,
                roughness: 0.35,
                ..Material::matte(LinearRgb::BLACK)
            },
            placement: Affine3A::from_translation(Vec3::new(0., middle, 0.001)),
        },
    ])
}

fn note(sheet: Sheet) -> Result<Object, MeshError> {
    const WIDTH: f32 = 0.2;
    Ok(Object {
        mesh: Mesh::rectangle(WIDTH, WIDTH * (sheet.size().height / sheet.size().width))?,
        material: Material {
            picture: Some(Picture::Sheet(sheet)),
            roughness: 0.9,
            ..Material::matte(LinearRgb::WHITE)
        },
        placement: Affine3A::from_translation(NOTE)
            * Affine3A::from_rotation_z(0.05)
            * Affine3A::from_rotation_x(-0.04),
    })
}

fn objects() -> Result<Vec<Object>, gpui_gltf::LoadError> {
    let mut objects = room();
    objects.extend(gpui_gltf::load(include_bytes!("desk.glb"))?);
    objects.extend(gpui_gltf::load(include_bytes!("pinboard.glb"))?);
    let on_desk = Affine3A::from_translation(CUP) * Affine3A::from_rotation_y(-0.45);
    let cup = gpui_gltf::load(include_bytes!("mug.glb"))?;
    objects.extend(cup.iter().map(|part| part.moved(on_desk)));
    Ok(objects)
}

/// Where the viewer stands and looks.
#[derive(Clone, Copy, PartialEq)]
struct Viewer {
    /// The head's turn to the side and up, each from -1 to 1.
    head: Vec2,
    /// How far the viewer walked towards the board, 0 to 1.
    walked: f32,
}

impl Viewer {
    /// Goes the part of the way to `goal` that belongs to `seconds`.
    fn towards(self, goal: Self, seconds: f32) -> Self {
        let part = 1. - (-7. * seconds).exp();
        let next = Self {
            head: self.head.lerp(goal.head, part),
            walked: self.walked + (goal.walked - self.walked) * part,
        };
        let close =
            next.head.distance(goal.head) < 0.001 && (next.walked - goal.walked).abs() < 0.0005;
        if close { goal } else { next }
    }

    fn camera(self) -> Option<Camera> {
        let far = Vec3::new(0.05, 1.42, 2.45);
        let near = Vec3::new(0.12, 1.16, 1.3);
        let eye = far.lerp(near, self.walked)
            + Vec3::new(self.head.x * 0.16, self.head.y * 0.08, 0.) * (1. - 0.5 * self.walked);
        let target = Vec3::new(0.05, 1.2, 0.).lerp(Vec3::new(0.1, 1.05, 0.1), self.walked)
            + Vec3::new(self.head.x * 0.4, self.head.y * 0.22, 0.);
        Camera::new(eye, target, 45_f32.to_radians())
    }
}

/// Counts frames while every frame is drawn anew.
struct FrameCounter {
    since: Instant,
    frames: u32,
    per_second: f32,
}

impl FrameCounter {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
            per_second: 0.,
        }
    }

    fn count(&mut self) {
        self.frames += 1;
        let seconds = self.since.elapsed().as_secs_f32();
        if seconds >= 0.5 {
            self.per_second = self.frames as f32 / seconds;
            self.frames = 0;
            self.since = Instant::now();
        }
    }
}

struct Office {
    objects: Vec<Object>,
    space: Arc<Space>,
    time: TimeOfDay,
    viewer: Viewer,
    goal: Viewer,
    last_frame: Option<Instant>,
    counter: Option<FrameCounter>,
    focus: FocusHandle,
    screen: (Sheet, Entity<Screen>),
    note: (Sheet, Entity<Note>),
}

impl Office {
    fn new(
        objects: Vec<Object>,
        screen: Sheet,
        note: Sheet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let time = TimeOfDay(11.);
        let viewer = Viewer {
            head: Vec2::ZERO,
            walked: 0.,
        };
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            space: Arc::new(Space::new(objects.clone(), time.lighting())),
            objects,
            time,
            viewer,
            goal: viewer,
            last_frame: None,
            counter: None,
            focus,
            screen: (screen, cx.new(|cx| Screen::new(window, cx))),
            note: (note, cx.new(|cx| Note::new(window, cx))),
        }
    }

    fn move_viewer(&mut self, window: &mut Window) {
        let now = Instant::now();
        let seconds = self
            .last_frame
            .replace(now)
            .map_or(1. / 60., |last| (now - last).as_secs_f32().min(0.1));
        self.viewer = self.viewer.towards(self.goal, seconds);
        if let Some(counter) = &mut self.counter {
            counter.count();
            // Too little to see, but enough for a new picture.
            self.viewer.head.x += if counter.frames.is_multiple_of(2) {
                1e-5
            } else {
                -1e-5
            };
        }
        if self.viewer != self.goal || self.counter.is_some() {
            window.request_animation_frame();
        } else {
            self.last_frame = None;
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let time = match event.keystroke.key.as_str() {
            "left" => self.time.later(-1.),
            "right" => self.time.later(1.),
            "space" => {
                self.counter = match self.counter {
                    Some(_) => None,
                    None => Some(FrameCounter::new()),
                };
                self.time
            }
            _ => return,
        };
        if time != self.time {
            self.time = time;
            self.space = Arc::new(Space::new(self.objects.clone(), time.lighting()));
        }
        cx.notify();
    }
}

impl Render for Office {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.move_viewer(window);
        let picture = self.viewer.camera().map(|camera| {
            let (screen, screen_content) = &self.screen;
            let (note, note_content) = &self.note;
            space_view(self.space.clone(), camera)
                .size_full()
                .sheet(*screen, screen_content.clone())
                .sheet(*note, note_content.clone())
        });
        let speed = self.counter.as_ref().map(|counter| {
            div()
                .absolute()
                .bottom_2()
                .left_2()
                .px_2()
                .rounded_md()
                .bg(rgb(0x202020))
                .text_color(rgb(0xffffff))
                .child(format!("{:.0} fps", counter.per_second))
        });
        div()
            .size_full()
            .bg(rgb(0x202020))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(cx.listener(|office, event: &MouseMoveEvent, window, cx| {
                let size = window.viewport_size();
                office.goal.head = Vec2::new(
                    event.position.x / size.width * 2. - 1.,
                    1. - event.position.y / size.height * 2.,
                );
                cx.notify();
            }))
            .on_scroll(cx.listener(|office, event: &ScrollEvent, _, cx| {
                let notches = event.delta.pixel_delta(px(20.)).y / px(20.);
                office.goal.walked = (office.goal.walked + notches * 0.04).clamp(0., 1.);
                cx.notify();
            }))
            .children(picture)
            .children(speed)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    env_logger::init();
    let screen = Sheet::new(Screen::SIZE)?;
    let paper = Sheet::new(Note::SIZE)?;
    let mut objects = objects()?;
    let on_desk = Affine3A::from_translation(MONITOR) * Affine3A::from_rotation_y(-0.35);
    objects.extend(monitor(screen)?.iter().map(|part| part.moved(on_desk)));
    objects.push(note(paper)?);
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_focus::init(cx);
        let bounds = Bounds::centered(None, size(px(1600.), px(1000.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| Office::new(objects, screen, paper, window, cx))
        })
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
    Ok(())
}
