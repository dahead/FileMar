//! One frame of the first-person view: the room follows the list, the player moves for the time since the last
//! frame, the world is drawn into a small image shown with crisp nearest-neighbor pixels, and the overlays (labels,
//! crosshair, aimed item, status bar, messages, open panels) are drawn on top at the screen's own resolution.
//! Frames are asked for only while something moves.

use super::super::FileList;
use super::super::geom::Rect;
use super::super::text::Painter;
use super::render::{self, DoorLook, SpriteDraw};
use super::{Overlay, Target};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_core::fps::room::Opening;
use filemar_core::fps::settings::Action;
use filemar_core::fps::weapon::Weapon;
use gpui::{Bounds, Context, Corners, Hitbox, Pixels, RenderImage, Window};
use std::sync::Arc;

impl FileList {
    pub(in crate::list) fn paint_fps(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let area = Rect::from_bounds(bounds);
        (self.body, self.origin, self.fps.area) = (area, area.min, area);
        self.fps_sync();
        self.fps_scan();
        let now = crate::anim::now();
        let focused = self.focus.is_focused(window);
        if !focused {
            self.fps.held = 0;
        }
        self.fps.run = window.modifiers().shift;
        self.fps_check_lock(window, focused);
        let mut moving = self.fps_step(now, cx);
        let beam = self.fps_beam_frame(now, cx);
        moving |= beam > 0.0;
        self.fps_sync();
        let s = &Shared::get(cx).settings;
        let reduce = crate::anim::transitions_off(s);
        let (fov, bob_on, lines) = (s.fps.fov as f32, s.fps.head_bob && !reduce, s.fps.pixels.lines());
        let lines = (lines as f32).min(area.height() * window.scale_factor()).max(60.0);
        let w = (lines * area.width() / area.height().max(1.0)).round().max(80.0) as usize;
        self.fps.canvas.resize(w, lines as usize);
        let walking = self.fps.held != 0 || self.fps.glide.is_some();
        let p = self.fps.player;
        let bob = if bob_on && walking {
            (p.walked * tf::BOB_RATE * std::f32::consts::PI).sin().abs() * tf::BOB_HEIGHT
        } else {
            0.0
        };
        moving |= self.fps_build_draws(now, reduce);
        let flash = match self.fps.fired {
            Some(t) if !reduce && now - t < tf::FLASH as f64 => {
                moving = true;
                1.0 - ((now - t) as f32 / tf::FLASH)
            }
            _ => 0.0,
        };
        let accent = rgb(self.palette.accent);
        let mut sprites = std::mem::take(&mut self.fps.sprites);
        let scene = render::Scene {
            room: &self.fps.room,
            player: p,
            fov: fov.to_radians(),
            theme: self.fps.theme,
            light: self.fps.light,
            doors: &self.fps.doors,
            bob,
            flash,
            weapon: (!matches!(self.fps.overlay, Overlay::Automap)).then(|| self.fps.weapon.index()),
            beam,
            reach: if self.fps.weapon == Weapon::Beam { tf::BEAM_RANGE } else { tf::AIM_RANGE },
            accent,
        };
        let aim = render::render(&mut self.fps.canvas, &scene, &mut sprites);
        self.fps.aim = aim.map(|a| match a {
            render::Aim::Sprite(i) => Target::File(sprites[i].item),
            render::Aim::Door(d) => Target::Door(d),
        });
        self.fps.sprites = sprites;
        let image = self.fps_upload();
        if let Some(old) = self.fps.image.replace(image.clone()) {
            let _ = window.drop_image(old);
        }
        let _ = window.paint_image_pixelated(bounds, Corners::default(), image, 0);
        let cam = render::Camera::new(&p, fov.to_radians(), w, lines as usize, bob);
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            self.fps_paint_labels(pt, &cam);
            self.fps_paint_crosshair(pt);
            self.fps_paint_aimed(pt);
            self.fps_paint_hud(pt);
            self.fps_paint_hint(pt);
            match &self.fps.overlay {
                Overlay::Automap => self.fps_paint_automap(pt),
                Overlay::Inventory => self.fps_paint_inventory(pt),
                Overlay::List(_) => self.fps_paint_list(pt),
                Overlay::None => {}
            }
        });
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// The world image as a GPUI image.
    fn fps_upload(&self) -> Arc<RenderImage> {
        let c = &self.fps.canvas;
        let buffer = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.bgra())
            .unwrap_or_else(|| image::RgbaImage::new(c.w as u32, c.h as u32));
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
    }

    /// The view is not shown: the pointer goes free and the last image leaves the atlas.
    pub(in crate::list) fn fps_release(&mut self, window: &mut Window) {
        if self.fps.look.locked {
            self.fps.look.locked = false;
            window.unlock_pointer();
        }
        if let Some(old) = self.fps.image.take() {
            let _ = window.drop_image(old);
        }
        self.fps.held = 0;
    }

    /// Moves the player for the time since the last frame; returns whether the next frame moves on.
    fn fps_step(&mut self, now: f64, cx: &mut Context<Self>) -> bool {
        let dt = self.fps.last.map_or(0.0, |t| ((now - t) as f32).min(tf::STEP_MAX));
        if let Some((glide, _)) = &self.fps.glide {
            let ((x, y, angle), done) = glide.at(now);
            let p = &mut self.fps.player;
            let d = ((x - p.x).powi(2) + (y - p.y).powi(2)).sqrt();
            (p.x, p.y, p.angle, p.walked) = (x, y, angle, p.walked + d);
            p.settle(&self.fps.room, dt);
            if done && let Some((_, then)) = self.fps.glide.take() {
                self.fps_then(then, cx);
            }
            self.fps.last = Some(now);
            return true;
        }
        let held = |a: Action| if self.fps.held & keys_bit(a) != 0 { 1.0 } else { 0.0 };
        let forward = held(Action::Forward) - held(Action::Back);
        let right = held(Action::StrafeRight) - held(Action::StrafeLeft);
        let turn = held(Action::TurnRight) - held(Action::TurnLeft);
        let ground = self.fps.room.ground(self.fps.player.x, self.fps.player.y);
        if forward == 0.0 && right == 0.0 && turn == 0.0 && self.fps.player.z == ground {
            self.fps.last = None;
            return false;
        }
        let speed = tf::WALK_SPEED * if self.fps.run { tf::RUN_FACTOR } else { 1.0 } * dt;
        let norm = if forward != 0.0 && right != 0.0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
        let room = &self.fps.room;
        self.fps.player.walk(room, forward * speed * norm, right * speed * norm);
        self.fps.player.turn(turn * tf::TURN_SPEED * dt);
        self.fps.player.settle(room, dt);
        self.fps.last = Some(now);
        true
    }

    /// The looks of the doors and the sprites of this frame; returns whether one of them is still animating.
    fn fps_build_draws(&mut self, now: f64, reduce: bool) -> bool {
        let aimed = self.fps.aim;
        let mut doors = std::mem::take(&mut self.fps.doors);
        doors.clear();
        for (d, door) in self.fps.room.doors.iter().enumerate() {
            let item = match door.opening {
                Opening::Folder(i) => Some(i),
                _ => None,
            };
            let height = match door.opening {
                Opening::Folder(i) => self.fps_door_height(i),
                _ => tf::DOOR_MAX,
            };
            doors.push(DoorLook {
                kind: self.fps_door_kind(d),
                height,
                tagged: item.is_some_and(|i| self.sel.is_selected(i)),
                aimed: aimed == Some(Target::Door(d as u16)),
            });
        }
        self.fps.doors = doors;
        let mut sprites = std::mem::take(&mut self.fps.sprites);
        sprites.clear();
        let today =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut animating = false;
        for s in &self.fps.room.spots {
            let it = self.listing.item(s.item as usize);
            let mut look = 0;
            if self.sel.is_selected(s.item) {
                look |= render::TAGGED;
            }
            if aimed == Some(Target::File(s.item)) {
                look |= render::AIMED;
            }
            if it.is_hidden() {
                look |= render::HIDDEN;
            }
            let age = today - it.modified;
            if (0..tf::RECENT_SECS).contains(&age) {
                look |= render::RECENT;
            } else if age > tf::OLD_SECS {
                look |= render::OLD;
            }
            let grow = if reduce { 1.0 } else { self.fps_spawn_scale(s.item, now) };
            animating |= grow < 1.0;
            sprites.push(SpriteDraw {
                x: s.x,
                y: s.y,
                z: self.fps.room.ground(s.x, s.y),
                art: super::art::class_index(self.fps_class(s.item)) as u8,
                scale: sprite_scale(it.size) * grow,
                look,
                alpha: 1.0,
                item: s.item,
                depth: 0.0,
            });
        }
        animating |= self.fps_ghosts(now, &mut sprites);
        self.fps.sprites = sprites;
        animating
    }
}

/// The bit of a held action.
pub(super) fn keys_bit(a: Action) -> u32 {
    1 << (Action::ALL.iter().position(|&x| x == a).unwrap_or(31) as u32)
}

/// A file's sprite height for its size: logarithmic between the smallest and the largest.
fn sprite_scale(size: u64) -> f32 {
    let t = (((size as f64) + 1.0).log10() as f32 / tf::SPRITE_FULL_LOG).clamp(0.0, 1.0);
    tf::SPRITE_MIN + (tf::SPRITE_MAX - tf::SPRITE_MIN) * t
}

/// A palette color as `0xFFRRGGBB`.
pub(super) fn rgb(c: gpui::Rgba) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | b(c.r) << 16 | b(c.g) << 8 | b(c.b)
}
