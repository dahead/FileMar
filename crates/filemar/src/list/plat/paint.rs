//! One frame of the platformer view: the level follows the list, the character moves for the time since the last
//! frame, the camera follows with a look ahead, the level is drawn into a small image that the screen shows at a
//! whole multiple with crisp nearest-neighbor pixels, and the text (names, signposts, the info bubble, the bars,
//! open panels) is drawn on top at the screen's own resolution. Frames are asked for only while something moves.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::Painter;
use super::Plat;
use super::art::{self, IN_AIR, INTERACTING, RUNNING, STANDING};
use super::render::{self, AT, HIDDEN, OLD, ObjDraw, RECENT, STACK, Scene, TAGGED, WayOn};
use super::{Overlay, Then};
use crate::list::view_cx::ViewMut;
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_scenes::plat::TILE_PX;
use gpui::{Bounds, Context, Corners, Hitbox, Pixels, RenderImage, Window, px, size};
use std::sync::Arc;

const T: f32 = TILE_PX as f32;

impl Plat {
    /// The first part of a frame at time `now`: follows the list and moves the character. Runs in a view call of
    /// its own, so what a move leads to (a door taken to another folder) has happened when [`Self::paint_frame`] draws
    /// the frame; returns whether the next frame moves on.
    pub(super) fn advance_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        (bounds, now): (Bounds<Pixels>, f64),
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) -> bool {
        let area = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        self.paint.area = area;
        self.sync(vcx, cx);
        self.pick_theme(vcx, cx);
        self.groups(vcx);
        self.scan(vcx);
        if !vcx.core.focus().is_focused(window) {
            (self.player.held, self.player.pressed) = (0, 0);
        }
        self.player.run = window.modifiers().shift;
        self.step(vcx, now, cx)
    }

    /// Draws the frame [`Self::advance_frame`] moved on (`moving`: the next frame moves on).
    pub(super) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        (bounds, now, mut moving): (Bounds<Pixels>, f64, bool),
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        let area = Rect::from_bounds(bounds);
        let reduce = crate::anim::transitions_off(Shared::get(cx).settings());
        self.sync(vcx, cx);
        // The image: a whole multiple of its pixels fills the view.
        let scale = window.scale_factor();
        let lines = Shared::get(cx).settings().plat.pixels.lines() as f32;
        let k = (area.height() * scale / lines).floor().max(1.0);
        let (w, h) = ((area.width() * scale / k).ceil().max(16.0), (area.height() * scale / k).ceil().max(16.0));
        self.paint.canvas.resize(w as usize, h as usize);
        self.paint.px = k / scale;
        moving |= self.camera(now, reduce);
        moving |= self.build_draws(vcx, now, reduce);
        let (iris, closing) = self.iris(vcx, now, reduce);
        moving |= closing;
        let pose = self.player.pose.filter(|p| now - p.0 < tp::POSE as f64);
        moving |= pose.is_some();
        let b = self.player.body;
        let frame = match pose {
            Some((_, true)) => art::BLINKING,
            Some(_) => INTERACTING,
            None if !b.grounded() => IN_AIR,
            None if b.vx().abs() > 0.5 => RUNNING + ((b.walked() * 1.4) as usize % 4),
            None => STANDING,
        };
        let theme = art::THEMES[self.paint.theme];
        let a = art::art();
        let (theme, tiles) = if self.course.cave {
            (theme.cave(), &a.caves[self.paint.theme])
        } else {
            (theme, &a.tiles[self.paint.theme])
        };
        let way_on = if self.course.part + 1 < self.parts(&vcx.read()) || self.next_folder().is_some() {
            WayOn::Open
        } else {
            WayOn::None
        };
        let draws = std::mem::take(&mut self.paint.draws);
        moving |= self.thumbnails(vcx, &draws, cx);
        let thumbs = std::mem::take(&mut self.exhibits.thumbs);
        let mut houses = std::mem::take(&mut self.paint.house_draws);
        self.house_draws(&vcx.read(), self.camera.cam.map_or(0.0, |c| c.0), w, &mut houses);
        let fanned = self.fanned_range();
        let scene = Scene {
            level: &self.course.level,
            theme,
            tiles,
            cam: self.camera.cam.unwrap_or_default(),
            parallax: if reduce { 0.0 } else { 1.0 },
            seed: self.course.seed,
            objects: &draws,
            houses: &houses,
            fanned,
            thumbs: &thumbs,
            player: (b.x() * T, b.y() * T),
            frame,
            facing: b.facing(),
            carrying: !self.pack.carried.is_empty(),
            way_on,
            iris,
            accent: rgb(vcx.core.palette().accent),
            time: now as f32,
        };
        render::render(&mut self.paint.canvas, &scene);
        (self.paint.draws, self.paint.house_draws, self.exhibits.thumbs) = (draws, houses, thumbs);
        let image = self.upload();
        if let Some(old) = self.paint.image.replace(image.clone()) {
            let _ = window.drop_image(old);
        }
        let shown = Bounds { origin: bounds.origin, size: size(px(w * self.paint.px), px(h * self.paint.px)) };
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let _ = window.paint_image_pixelated(shown, Corners::default(), image, 0);
        });
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            self.paint_labels(vcx, pt);
            self.paint_bubble(vcx, pt);
            self.paint_hud(vcx, pt);
            self.paint_hint(pt);
            match &self.screen.overlay {
                Overlay::Map => self.paint_map(vcx, pt),
                Overlay::Overview => self.paint_overview(vcx, pt),
                Overlay::Backpack => self.paint_backpack(vcx, pt),
                Overlay::List(_) => self.paint_list(vcx, pt),
                Overlay::None => {}
            }
        });
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// The level image as a GPUI image.
    fn upload(&self) -> Arc<RenderImage> {
        let c = &self.paint.canvas;
        let buffer = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.bgra())
            .unwrap_or_else(|| image::RgbaImage::new(c.w as u32, c.h as u32));
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
    }

    /// The view is not shown: the last image leaves the atlas.
    pub(in crate::list) fn release(&mut self, window: &mut Window) {
        if let Some(old) = self.paint.image.take() {
            let _ = window.drop_image(old);
        }
        (self.player.held, self.player.pressed) = (0, 0);
    }

    /// Moves the camera towards the character (a look ahead where it walks); returns whether it still moves.
    /// Upright the camera holds the baseline a tile above the bottom bar, so the highest pedestal with its file and
    /// bell and the houses fit above it (the vertical budget of core `plat::terrain`); only where the view is too
    /// low for that does it follow the character up.
    fn camera(&mut self, now: f64, reduce: bool) -> bool {
        let c = &self.paint.canvas;
        let (w, h) = (c.w as f32, c.h as f32);
        let b = self.player.body;
        let width = self.course.level.width * T;
        let ahead = if b.vx().abs() > 0.5 { b.facing() * tp::LOOK_AHEAD * T } else { 0.0 };
        let mut tx = b.x() * T + ahead - w / 2.0;
        tx = if width <= w { (width - w) / 2.0 } else { tx.clamp(0.0, width - w) };
        let px = self.paint.px.max(0.01);
        let resting = filemar_scenes::plat::GROUND * T + T + tp::STRIP_HEIGHT / px - h;
        let head_room = b.y() * T - tp::HEAD_ROOM * T - tp::HUD_HEIGHT / px;
        let ty = resting.min(head_room);
        let dt = self.camera.cam_at.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let (cx, cy) = match self.camera.cam {
            Some((cx, cy)) if !reduce => {
                let kx = 1.0 - (-tp::FOLLOW_X * dt).exp();
                let ky = 1.0 - (-tp::FOLLOW_Y * dt).exp();
                (cx + (tx - cx) * kx, cy + (ty - cy) * ky)
            }
            _ => (tx, ty),
        };
        let settled = (cx - tx).abs() < 0.5 && (cy - ty).abs() < 0.5;
        self.camera.cam = Some(if settled { (tx, ty) } else { (cx, cy) });
        self.camera.cam_at = (!settled).then_some(now);
        !settled
    }

    /// The door transition: the circle's opening (`None`: no transition) and whether it still moves.
    fn iris(&mut self, vcx: &mut ViewMut<'_>, now: f64, reduce: bool) -> (Option<f32>, bool) {
        if reduce {
            self.camera.opened = None;
            return (None, self.camera.transition.is_some());
        }
        if let Some((t0, _)) = &self.camera.transition {
            let k = ((now - t0) as f32 / tp::IRIS).clamp(0.0, 1.0);
            return (Some(1.0 - k), true);
        }
        if let Some(t0) = self.camera.opened {
            // A slow folder keeps a small circle around the character until it is read (no frames meanwhile).
            if vcx.is_loading() {
                self.camera.opened = Some(now);
                return (Some(tp::IRIS_WAITING), false);
            }
            let k = tp::IRIS_WAITING + ((now - t0) as f32 / tp::IRIS).clamp(0.0, 1.0) * (1.0 - tp::IRIS_WAITING);
            if k >= 1.0 {
                self.camera.opened = None;
            }
            return (Some(k), true);
        }
        (None, false)
    }

    /// The objects in view as drawn this frame; returns whether one of them is still animating.
    fn build_draws(&mut self, vcx: &mut ViewMut<'_>, now: f64, reduce: bool) -> bool {
        let mut draws = std::mem::take(&mut self.paint.draws);
        draws.clear();
        let (cam_x, w) = (self.camera.cam.map_or(0.0, |c| c.0), self.paint.canvas.w as f32);
        let today =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut animating = false;
        for (k, o) in self.course.level.objects.iter().enumerate() {
            let (x, y) = (o.x * T, o.y * T);
            if x + 3.0 * T < cam_x || x - 3.0 * T > cam_x + w {
                continue;
            }
            let it = vcx.core.listing().item(o.item);
            let mut look = 0;
            if self.all_selected(&vcx.read(), o.item) {
                look |= TAGGED;
            }
            if o.count > 1 {
                look |= STACK;
            }
            if self.course.at == Some(k) {
                look |= AT;
            }
            if o.hidden {
                look |= HIDDEN;
            }
            let age = today - it.modified;
            if (0..tp::RECENT_SECS).contains(&age) {
                look |= RECENT;
            } else if age > tp::OLD_SECS {
                look |= OLD;
            }
            let pic = self.pic(&vcx.read(), o.item);
            let (drop, alpha) = if reduce { (0.0, 1.0) } else { self.drop_in(&vcx.read(), o.item, now) };
            animating |= alpha < 1.0;
            let ring = match self.screen.rang {
                Some((r, t)) if vcx.core.content().resolve(r) == Some(o.item) && !reduce => (now - t) as f32,
                _ => -1.0,
            };
            draws.push(ObjDraw {
                ring,
                item: o.item,
                pic,
                x,
                y: y - drop * T,
                look,
                alpha,
                seed: o.item.as_u32().wrapping_mul(2_654_435_761),
            });
        }
        animating |= self.ghosts(now, vcx.core, &mut draws);
        self.paint.draws = draws;
        animating
    }

    /// The character's feet in window coordinates.
    pub(super) fn player_screen(&self) -> V2 {
        let b = self.player.body;
        self.to_screen(b.x() * T, b.y() * T)
    }

    /// Window position of level pixel `(x, y)`.
    pub(super) fn to_screen(&self, x: f32, y: f32) -> V2 {
        let (cx, cy) = self.camera.cam.unwrap_or_default();
        let a = self.paint.area;
        v2(a.left() + (x - cx.round()) * self.paint.px, a.top() + (y - cy.round()) * self.paint.px)
    }

    /// Level pixel under window position `p`.
    pub(super) fn level_point(&self, p: V2) -> V2 {
        let (cx, cy) = self.camera.cam.unwrap_or_default();
        let a = self.paint.area;
        let k = self.paint.px.max(0.01);
        v2((p.x - a.left()) / k + cx.round(), (p.y - a.top()) / k + cy.round())
    }

    /// Starts the door transition towards `then` (at once with reduced motion).
    pub(super) fn go(&mut self, vcx: &mut ViewMut<'_>, then: Then, cx: &mut Context<FileList>) {
        self.player.auto = None;
        (self.player.held, self.player.pressed) = (0, 0);
        if crate::anim::transitions_off(Shared::get(cx).settings()) {
            return self.then(vcx, then, cx);
        }
        self.camera.transition = Some((crate::anim::now(), then));
        cx.notify();
    }
}

/// A palette color as `0xFFRRGGBB`.
fn rgb(c: gpui::Rgba) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | b(c.r) << 16 | b(c.g) << 8 | b(c.b)
}
