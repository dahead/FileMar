//! One frame of the first-person view: the room follows the list, the player moves for the time since the last
//! frame, the world is drawn into a small image shown with crisp nearest-neighbor pixels, and the overlays (labels,
//! crosshair, aimed item, status bar, messages, open panels) are drawn on top at the screen's own resolution.
//! Frames are asked for only while something moves.

use super::super::FileList;
use super::super::geom::Rect;
use super::super::text::Painter;
use super::Fps;
use super::render::{self, DoorLook, SpriteDraw};
use super::{Overlay, Target};
use crate::list::view_cx::ViewMut;
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_scenes::fps::Action;
use filemar_scenes::fps::Opening;
use filemar_scenes::fps::Weapon;
use gpui::{Bounds, Context, Corners, Hitbox, Pixels, RenderImage, Window};
use std::sync::Arc;

impl Fps {
    /// Paints a frame at time `now`; `arrived` tells that [`Self::arrive`] ended a glide or beam for it.
    pub(super) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        (bounds, now, arrived): (Bounds<Pixels>, f64, bool),
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        let area = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        self.paint.area = area;
        self.sync(vcx);
        self.scan(vcx);
        let focused = vcx.core.focus().is_focused(window);
        if !focused {
            self.steer.held = 0;
        }
        self.steer.run = window.modifiers().shift;
        self.check_lock(window, focused);
        let mut moving = self.step(now) || arrived;
        let beam = self.beam_strength(now);
        moving |= beam > 0.0;
        self.sync(vcx);
        let s = &Shared::get(cx).settings();
        let reduce = crate::anim::transitions_off(s);
        let (fov, bob_on, lines) = (s.fps.fov as f32, s.fps.head_bob && !reduce, s.fps.pixels.lines());
        let lines = (lines as f32).min(area.height() * window.scale_factor()).max(60.0);
        let w = (lines * area.width() / area.height().max(1.0)).round().max(80.0) as usize;
        self.paint.canvas.resize(w, lines as usize);
        let walking = self.steer.held != 0 || self.steer.glide.is_some();
        let p = self.steer.player;
        let bob = if bob_on && walking {
            (p.walked() * tf::BOB_RATE * std::f32::consts::PI).sin().abs() * tf::BOB_HEIGHT
        } else {
            0.0
        };
        moving |= self.build_draws(vcx, now, reduce);
        let flash = match self.arms.fired {
            Some(t) if !reduce && now - t < tf::FLASH as f64 => {
                moving = true;
                1.0 - ((now - t) as f32 / tf::FLASH)
            }
            _ => 0.0,
        };
        let accent = rgb(vcx.core.palette().accent);
        let mut sprites = std::mem::take(&mut self.paint.sprites);
        let scene = render::Scene {
            room: &self.level.room,
            player: p,
            fov: fov.to_radians(),
            theme: self.paint.theme,
            light: self.paint.light,
            doors: &self.paint.doors,
            bob,
            flash,
            weapon: (!matches!(self.screen.overlay, Overlay::Automap)).then(|| self.arms.weapon.index()),
            beam,
            reach: if self.arms.weapon == Weapon::Beam { tf::BEAM_RANGE } else { tf::AIM_RANGE },
            accent,
        };
        let aim = render::render(&mut self.paint.canvas, &scene, &mut sprites);
        self.arms.aim = aim.and_then(|a| match a {
            render::Aim::Sprite(i) => sprites[i].item.map(Target::File),
            render::Aim::Door(d) => Some(Target::Door(d)),
        });
        self.paint.sprites = sprites;
        let image = self.upload();
        if let Some(old) = self.paint.image.replace(image.clone()) {
            let _ = window.drop_image(old);
        }
        let _ = window.paint_image_pixelated(bounds, Corners::default(), image, 0);
        let cam = render::Camera::new(&p, fov.to_radians(), w, lines as usize, bob);
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            self.paint_labels(vcx, pt, &cam);
            self.paint_crosshair(&vcx.read(), pt);
            self.paint_aimed(&vcx.read(), pt);
            self.paint_hud(vcx, pt);
            self.paint_hint(pt);
            match &self.screen.overlay {
                Overlay::Automap => self.paint_automap(vcx, pt),
                Overlay::Inventory => self.paint_inventory(vcx, pt),
                Overlay::List(_) => self.paint_list(vcx, pt),
                Overlay::None => {}
            }
        });
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// The world image as a GPUI image.
    fn upload(&self) -> Arc<RenderImage> {
        let c = &self.paint.canvas;
        let buffer = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.bgra())
            .unwrap_or_else(|| image::RgbaImage::new(c.w as u32, c.h as u32));
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
    }

    /// The view is not shown: the pointer goes free and the last image leaves the atlas.
    pub(in crate::list) fn release(&mut self, window: &mut Window) {
        if self.steer.look.locked {
            self.steer.look.locked = false;
            window.unlock_pointer();
        }
        if let Some(old) = self.paint.image.take() {
            let _ = window.drop_image(old);
        }
        self.steer.held = 0;
    }

    /// A glide or beam that ended by `now` does what it was for (a door walked through shows its folder). Runs in
    /// a view call of its own before the frame is painted, so the frame already shows where it led; returns
    /// whether one ended.
    pub(super) fn arrive(&mut self, vcx: &mut ViewMut<'_>, now: f64, cx: &mut Context<FileList>) -> bool {
        let mut arrived = false;
        if self.steer.glide.as_ref().is_some_and(|(glide, _)| glide.at(now).1) {
            self.glide_to(now);
            if let Some((_, then)) = self.steer.glide.take() {
                self.then(vcx, then, cx);
            }
            arrived = true;
        }
        if self.arms.beam.as_ref().is_some_and(|(start, _)| (now - start) as f32 / tf::BEAM >= 1.0)
            && let Some((_, then)) = self.arms.beam.take()
        {
            self.then(vcx, then, cx);
        }
        arrived
    }

    /// Moves the player along the running glide to where it is at `now`.
    fn glide_to(&mut self, now: f64) {
        let dt = self.steer.last.map_or(0.0, |t| ((now - t) as f32).min(tf::STEP_MAX));
        let Some((glide, _)) = &self.steer.glide else { return };
        let ((x, y, angle), _) = glide.at(now);
        self.steer.player.glide_to(x, y, angle);
        self.steer.player.settle(&self.level.room, dt);
        self.steer.last = Some(now);
    }

    /// Moves the player for the time since the last frame; returns whether the next frame moves on.
    fn step(&mut self, now: f64) -> bool {
        let dt = self.steer.last.map_or(0.0, |t| ((now - t) as f32).min(tf::STEP_MAX));
        if self.steer.glide.is_some() {
            self.glide_to(now);
            return true;
        }
        let held = |a: Action| if self.steer.held & keys_bit(a) != 0 { 1.0 } else { 0.0 };
        let forward = held(Action::Forward) - held(Action::Back);
        let right = held(Action::StrafeRight) - held(Action::StrafeLeft);
        let turn = held(Action::TurnRight) - held(Action::TurnLeft);
        let ground = self.level.room.ground(self.steer.player.x(), self.steer.player.y());
        if forward == 0.0 && right == 0.0 && turn == 0.0 && self.steer.player.z() == ground {
            self.steer.last = None;
            return false;
        }
        let speed = tf::WALK_SPEED * if self.steer.run { tf::RUN_FACTOR } else { 1.0 } * dt;
        let norm = if forward != 0.0 && right != 0.0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
        let room = &self.level.room;
        self.steer.player.walk(room, forward * speed * norm, right * speed * norm);
        self.steer.player.turn(turn * tf::TURN_SPEED * dt);
        self.steer.player.settle(room, dt);
        self.steer.last = Some(now);
        true
    }

    /// The looks of the doors and the sprites of this frame; returns whether one of them is still animating.
    fn build_draws(&mut self, vcx: &mut ViewMut<'_>, now: f64, reduce: bool) -> bool {
        let aimed = self.arms.aim;
        let mut doors = std::mem::take(&mut self.paint.doors);
        doors.clear();
        for (d, door) in self.level.room.doors().iter().enumerate() {
            let item = match door.opening {
                Opening::Folder(i) => Some(i),
                _ => None,
            };
            let height = match door.opening {
                Opening::Folder(i) => self.door_height(&vcx.read(), i),
                _ => tf::DOOR_MAX,
            };
            doors.push(DoorLook {
                kind: self.door_kind(&vcx.read(), d),
                height,
                tagged: item.is_some_and(|i| vcx.core.sel().is_selected(i)),
                aimed: aimed == Some(Target::Door(d as u16)),
            });
        }
        self.paint.doors = doors;
        let mut sprites = std::mem::take(&mut self.paint.sprites);
        sprites.clear();
        let today =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut animating = false;
        for s in self.level.room.spots() {
            let it = vcx.core.listing().item(s.item);
            let mut look = 0;
            if vcx.core.sel().is_selected(s.item) {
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
            let grow = if reduce { 1.0 } else { self.spawn_scale(&vcx.read(), s.item, now) };
            animating |= grow < 1.0;
            sprites.push(SpriteDraw {
                x: s.x,
                y: s.y,
                z: self.level.room.ground(s.x, s.y),
                art: super::art::class_index(self.class(&vcx.read(), s.item)) as u8,
                scale: sprite_scale(it.size) * grow,
                look,
                alpha: 1.0,
                item: Some(s.item),
                depth: 0.0,
            });
        }
        animating |= self.ghosts(now, &mut sprites);
        self.paint.sprites = sprites;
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
