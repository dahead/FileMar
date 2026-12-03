//! One frame of the first-person view: the room follows the list, the player moves for the time since the last
//! frame, the world is drawn into a small image shown with crisp nearest-neighbor pixels, and the overlays (labels,
//! crosshair, aimed item, status bar, messages, open panels) are drawn on top at the screen's own resolution.
//! Frames are asked for only while something moves.

use super::level::{Level, class};
use super::live::Watch;
use super::render::{self, DoorLook, SpriteDraw};
use super::{Fps, Overlay, Target, labels};
use crate::model::Opening;
use crate::model::Weapon;
use crate::theme as tf;
use filemar_fs::time::Timestamp;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::Painter;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_roles::{FrameInfo, ViewPaint};
use gpui::App;
use gpui::{Bounds, Corners, Hitbox, Pixels, RenderImage, Window};
use std::sync::Arc;

/// What a frame is drawn with: the canvas, the world image of the last frame (dropped from the atlas when the next
/// one replaces it), the view's area, and the sprites and doors drawn.
#[derive(Default)]
pub(crate) struct FpsCanvas {
    pub(crate) canvas: render::Canvas,
    image: Option<Arc<RenderImage>>,
    pub(crate) area: Rect,
    pub(crate) sprites: Vec<render::SpriteDraw>,
    pub(crate) doors: Vec<render::DoorLook>,
}

impl ViewPaint for Fps {
    /// A glide or beam that ended does what it was for (a door walked through shows its folder) before the frame is
    /// painted, so the frame already shows where it led.
    fn advance(&mut self, vcx: &mut ViewMut<'_>, _: Bounds<Pixels>, _: &mut Window, _: &mut App) -> FrameInfo {
        let now = filemar_ui_base::anim::now();
        let mut arrived = false;
        if self.steer.glide.as_ref().is_some_and(|(glide, _)| glide.at(now).1) {
            self.steer.glide_to(now, &self.level.room);
            if let Some((_, then)) = self.steer.glide.take() {
                self.then(vcx, then);
            }
            arrived = true;
        }
        if self.arms.beam.as_ref().is_some_and(|(start, _)| (now - start) as f32 / tf::BEAM >= 1.0)
            && let Some((_, then)) = self.arms.beam.take()
        {
            self.then(vcx, then);
        }
        FrameInfo { now, more: arrived }
    }

    /// Paints a frame at `f.now`; `f.more` tells that `advance` ended a glide or beam for it.
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        f: FrameInfo,
        _: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (now, arrived) = (f.now, f.more);
        let area = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        self.paint.area = area;
        self.sync(vcx);
        self.watch.counts.scan(vcx);
        let focused = vcx.core.focus().is_focused(window);
        if !focused {
            self.steer.held = 0;
        }
        self.steer.run = window.modifiers().shift;
        let panel = !matches!(self.screen.overlay, Overlay::None);
        self.steer.look.check_lock(window, focused, panel);
        let mut moving = self.steer.step(now, &self.level.room) || arrived;
        let beam = self.arms.beam_strength(now);
        moving |= beam > 0.0;
        self.sync(vcx);
        let s = &vcx.host().settings(cx);
        let reduce = filemar_ui_base::anim::transitions_off(s);
        let prefs = super::PREFS.get(&s.views);
        let (fov, bob_on, lines) = (prefs.fov as f32, prefs.head_bob && !reduce, prefs.pixels.lines());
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
        moving |= self.paint.build_draws(vcx, now, reduce, &self.level, self.arms.aim, &mut self.watch);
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
            theme: self.level.theme,
            light: self.level.light,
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
        let image = self.paint.upload();
        if let Some(old) = self.paint.image.replace(image.clone()) {
            let _ = window.drop_image(old);
        }
        let _ = window.paint_image_pixelated(bounds, Corners::default(), image, 0);
        let cam = render::Camera::new(&p, fov.to_radians(), w, lines as usize, bob);
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            self.paint.paint_labels(vcx, pt, &cam, &self.level, &self.watch.counts, p);
            labels::paint_crosshair(&vcx.read(), pt, area);
            labels::paint_aimed(&vcx.read(), pt, area, &self.level, self.arms.aim, &self.watch.counts);
            self.screen.paint_hud(vcx, pt, area, &self.level, &self.pack, &self.arms);
            self.screen.paint_hint(vcx.host(), pt, area);
            match &self.screen.overlay {
                Overlay::Automap => self.screen.paint_automap(vcx, pt, area, &self.level, p),
                Overlay::Inventory => self.screen.paint_inventory(vcx, pt, area, &self.pack),
                Overlay::List(_) => self.screen.paint_list(vcx, pt, area),
                Overlay::None => {}
            }
        });
        if moving {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl FpsCanvas {
    /// The world image as a GPUI image.
    fn upload(&self) -> Arc<RenderImage> {
        let c = &self.canvas;
        let buffer = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.bgra())
            .unwrap_or_else(|| image::RgbaImage::new(c.w as u32, c.h as u32));
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
    }

    /// The last image leaves the atlas (the view is not shown).
    pub(crate) fn drop_image(&mut self, window: &mut Window) {
        if let Some(old) = self.image.take() {
            let _ = window.drop_image(old);
        }
    }

    /// Where the rename field shows: under the aimed item's panel.
    pub(crate) fn field_rect(&self, height: f32) -> Rect {
        let a = self.area;
        let w = tf::PANEL_W.min(a.width() - 32.0);
        Rect::from_min_size(v2(a.center().x - w / 2.0, a.top() + 110.0), v2(w, height))
    }

    /// The looks of `level`'s doors and the sprites of this frame (`aimed`: what the crosshair is on); returns
    /// whether one of them is still animating.
    fn build_draws(
        &mut self,
        vcx: &mut ViewMut<'_>,
        now: f64,
        reduce: bool,
        level: &Level,
        aimed: Option<Target>,
        watch: &mut Watch,
    ) -> bool {
        let mut doors = std::mem::take(&mut self.doors);
        doors.clear();
        for (d, door) in level.room.doors().iter().enumerate() {
            let item = match door.opening {
                Opening::Folder(i) => Some(i),
                _ => None,
            };
            let height = match door.opening {
                Opening::Folder(i) => watch.counts.door_height(&vcx.read(), i),
                _ => tf::DOOR_MAX,
            };
            doors.push(DoorLook {
                kind: level.door_kind(&vcx.read(), d),
                height,
                tagged: item.is_some_and(|i| vcx.core.sel().is_selected(i)),
                aimed: aimed == Some(Target::Door(d as u16)),
            });
        }
        self.doors = doors;
        let mut sprites = std::mem::take(&mut self.sprites);
        sprites.clear();
        let today =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut animating = false;
        for s in level.room.spots() {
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
            let age = today - it.modified.map_or(0, Timestamp::unix);
            if (0..tf::RECENT_SECS).contains(&age) {
                look |= render::RECENT;
            } else if age > tf::OLD_SECS {
                look |= render::OLD;
            }
            let grow = if reduce { 1.0 } else { watch.live.spawn_scale(&vcx.read(), s.item, now) };
            animating |= grow < 1.0;
            sprites.push(SpriteDraw {
                x: s.x,
                y: s.y,
                z: level.room.ground(s.x, s.y),
                art: super::art::class_index(class(&vcx.read(), s.item)) as u8,
                scale: sprite_scale(it.size) * grow,
                look,
                alpha: 1.0,
                item: Some(s.item),
                depth: 0.0,
            });
        }
        animating |= watch.live.ghosts(now, &mut sprites);
        self.sprites = sprites;
        animating
    }
}

/// A file's sprite height for its size: logarithmic between the smallest and the largest.
fn sprite_scale(size: u64) -> f32 {
    let t = (((size as f64) + 1.0).log10() as f32 / tf::SPRITE_FULL_LOG).clamp(0.0, 1.0);
    tf::SPRITE_MIN + (tf::SPRITE_MAX - tf::SPRITE_MIN) * t
}

/// A palette color as `0xFFRRGGBB`.
pub(crate) fn rgb(c: gpui::Rgba) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | b(c.r) << 16 | b(c.g) << 8 | b(c.b)
}
