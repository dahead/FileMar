//! One frame of the platformer view: the level follows the list, the character moves for the time since the last
//! frame, the camera follows with a look ahead, the level is drawn into a small image that the screen shows at a
//! whole multiple with crisp nearest-neighbor pixels, and the text (names, signposts, the info bubble, the bars,
//! open panels) is drawn on top at the screen's own resolution. Frames are asked for only while something moves.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::Painter;
use super::art::{self, IN_AIR, INTERACTING, RUNNING, STANDING};
use super::render::{self, AT, HIDDEN, OLD, ObjDraw, RECENT, STACK, Scene, TAGGED, WayOn};
use super::{Overlay, Then};
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_core::plat::level::TILE_PX;
use gpui::{Bounds, Context, Corners, Hitbox, Pixels, RenderImage, Window, px, size};
use std::sync::Arc;

const T: f32 = TILE_PX as f32;

impl FileList {
    pub(in crate::list) fn paint_plat(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let area = Rect::from_bounds(bounds);
        (self.core.body, self.core.origin, self.views.plat.area) = (area, area.min, area);
        self.plat_sync(cx);
        self.plat_pick_theme(cx);
        self.plat_groups();
        self.plat_scan();
        let now = crate::anim::now();
        if !self.core.focus.is_focused(window) {
            (self.views.plat.held, self.views.plat.pressed) = (0, 0);
        }
        self.views.plat.run = window.modifiers().shift;
        let reduce = crate::anim::transitions_off(&Shared::get(cx).settings);
        let mut moving = self.plat_step(now, cx);
        self.plat_sync(cx);
        // The image: a whole multiple of its pixels fills the view.
        let scale = window.scale_factor();
        let lines = Shared::get(cx).settings.plat.pixels.lines() as f32;
        let k = (area.height() * scale / lines).floor().max(1.0);
        let (w, h) = ((area.width() * scale / k).ceil().max(16.0), (area.height() * scale / k).ceil().max(16.0));
        self.views.plat.canvas.resize(w as usize, h as usize);
        self.views.plat.px = k / scale;
        moving |= self.plat_camera(now, reduce);
        moving |= self.plat_build_draws(now, reduce);
        let (iris, closing) = self.plat_iris(now, reduce);
        moving |= closing;
        let pose = self.views.plat.pose.filter(|p| now - p.0 < tp::POSE as f64);
        moving |= pose.is_some();
        let b = self.views.plat.body;
        let frame = match pose {
            Some((_, true)) => art::BLINKING,
            Some(_) => INTERACTING,
            None if !b.grounded => IN_AIR,
            None if b.vx.abs() > 0.5 => RUNNING + ((b.walked * 1.4) as usize % 4),
            None => STANDING,
        };
        let theme = art::THEMES[self.views.plat.theme];
        let a = art::art();
        let (theme, tiles) = if self.views.plat.cave {
            (theme.cave(), &a.caves[self.views.plat.theme])
        } else {
            (theme, &a.tiles[self.views.plat.theme])
        };
        let way_on = if self.views.plat.part + 1 < self.plat_parts() || self.plat_next_folder().is_some() {
            WayOn::Open
        } else {
            WayOn::None
        };
        let draws = std::mem::take(&mut self.views.plat.draws);
        moving |= self.plat_thumbnails(&draws, cx);
        let thumbs = std::mem::take(&mut self.views.plat.thumbs);
        let mut houses = std::mem::take(&mut self.views.plat.house_draws);
        self.plat_house_draws(self.views.plat.cam.map_or(0.0, |c| c.0), w, &mut houses);
        let fanned = self.plat_fanned_range();
        let plat = &mut *self.views.plat;
        let scene = Scene {
            level: &plat.level,
            theme,
            tiles,
            cam: plat.cam.unwrap_or_default(),
            parallax: if reduce { 0.0 } else { 1.0 },
            seed: plat.seed,
            objects: &draws,
            houses: &houses,
            fanned,
            thumbs: &thumbs,
            player: (b.x * T, b.y * T),
            frame,
            facing: b.facing,
            carrying: !plat.backpack.is_empty(),
            way_on,
            iris,
            accent: rgb(self.core.palette.accent),
            time: now as f32,
        };
        render::render(&mut plat.canvas, &scene);
        (self.views.plat.draws, self.views.plat.house_draws, self.views.plat.thumbs) = (draws, houses, thumbs);
        let image = self.plat_upload();
        if let Some(old) = self.views.plat.image.replace(image.clone()) {
            let _ = window.drop_image(old);
        }
        let shown =
            Bounds { origin: bounds.origin, size: size(px(w * self.views.plat.px), px(h * self.views.plat.px)) };
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let _ = window.paint_image_pixelated(shown, Corners::default(), image, 0);
        });
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            self.plat_paint_labels(pt);
            self.plat_paint_bubble(pt);
            self.plat_paint_hud(pt);
            self.plat_paint_hint(pt);
            match &self.views.plat.overlay {
                Overlay::Map => self.plat_paint_map(pt),
                Overlay::Overview => self.plat_paint_overview(pt),
                Overlay::Backpack => self.plat_paint_backpack(pt),
                Overlay::List(_) => self.plat_paint_list(pt),
                Overlay::None => {}
            }
        });
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    /// The level image as a GPUI image.
    fn plat_upload(&self) -> Arc<RenderImage> {
        let c = &self.views.plat.canvas;
        let buffer = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.bgra())
            .unwrap_or_else(|| image::RgbaImage::new(c.w as u32, c.h as u32));
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
    }

    /// The view is not shown: the last image leaves the atlas.
    pub(in crate::list) fn plat_release(&mut self, window: &mut Window) {
        if let Some(old) = self.views.plat.image.take() {
            let _ = window.drop_image(old);
        }
        (self.views.plat.held, self.views.plat.pressed) = (0, 0);
    }

    /// Moves the camera towards the character (a look ahead where it walks); returns whether it still moves.
    /// Upright the camera holds the baseline a tile above the bottom bar, so the highest pedestal with its file and
    /// bell and the houses fit above it (the vertical budget of core `plat::terrain`); only where the view is too
    /// low for that does it follow the character up.
    fn plat_camera(&mut self, now: f64, reduce: bool) -> bool {
        let c = &self.views.plat.canvas;
        let (w, h) = (c.w as f32, c.h as f32);
        let b = self.views.plat.body;
        let width = self.views.plat.level.width * T;
        let ahead = if b.vx.abs() > 0.5 { b.facing * tp::LOOK_AHEAD * T } else { 0.0 };
        let mut tx = b.x * T + ahead - w / 2.0;
        tx = if width <= w { (width - w) / 2.0 } else { tx.clamp(0.0, width - w) };
        let px = self.views.plat.px.max(0.01);
        let resting = filemar_core::plat::level::GROUND * T + T + tp::STRIP_HEIGHT / px - h;
        let head_room = b.y * T - tp::HEAD_ROOM * T - tp::HUD_HEIGHT / px;
        let ty = resting.min(head_room);
        let dt = self.views.plat.cam_at.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let (cx, cy) = match self.views.plat.cam {
            Some((cx, cy)) if !reduce => {
                let kx = 1.0 - (-tp::FOLLOW_X * dt).exp();
                let ky = 1.0 - (-tp::FOLLOW_Y * dt).exp();
                (cx + (tx - cx) * kx, cy + (ty - cy) * ky)
            }
            _ => (tx, ty),
        };
        let settled = (cx - tx).abs() < 0.5 && (cy - ty).abs() < 0.5;
        self.views.plat.cam = Some(if settled { (tx, ty) } else { (cx, cy) });
        self.views.plat.cam_at = (!settled).then_some(now);
        !settled
    }

    /// The door transition: the circle's opening (`None`: no transition) and whether it still moves.
    fn plat_iris(&mut self, now: f64, reduce: bool) -> (Option<f32>, bool) {
        if reduce {
            self.views.plat.opened = None;
            return (None, self.views.plat.transition.is_some());
        }
        if let Some((t0, _)) = &self.views.plat.transition {
            let k = ((now - t0) as f32 / tp::IRIS).clamp(0.0, 1.0);
            return (Some(1.0 - k), true);
        }
        if let Some(t0) = self.views.plat.opened {
            // A slow folder keeps a small circle around the character until it is read (no frames meanwhile).
            if self.is_loading() {
                self.views.plat.opened = Some(now);
                return (Some(tp::IRIS_WAITING), false);
            }
            let k = tp::IRIS_WAITING + ((now - t0) as f32 / tp::IRIS).clamp(0.0, 1.0) * (1.0 - tp::IRIS_WAITING);
            if k >= 1.0 {
                self.views.plat.opened = None;
            }
            return (Some(k), true);
        }
        (None, false)
    }

    /// The objects in view as drawn this frame; returns whether one of them is still animating.
    fn plat_build_draws(&mut self, now: f64, reduce: bool) -> bool {
        let mut draws = std::mem::take(&mut self.views.plat.draws);
        draws.clear();
        let (cam_x, w) = (self.views.plat.cam.map_or(0.0, |c| c.0), self.views.plat.canvas.w as f32);
        let today =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut animating = false;
        for (k, o) in self.views.plat.level.objects.iter().enumerate() {
            let (x, y) = (o.x * T, o.y * T);
            if x + 3.0 * T < cam_x || x - 3.0 * T > cam_x + w {
                continue;
            }
            let it = self.core.listing.item(o.item as usize);
            let mut look = 0;
            if self.plat_all_selected(o.item) {
                look |= TAGGED;
            }
            if o.count > 1 {
                look |= STACK;
            }
            if self.views.plat.at == Some(k) {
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
            let pic = self.plat_pic(o.item);
            let (drop, alpha) = if reduce { (0.0, 1.0) } else { self.plat_drop_in(o.item, now) };
            animating |= alpha < 1.0;
            let ring = match self.views.plat.rang {
                Some((item, t)) if item == o.item && !reduce => (now - t) as f32,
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
                seed: o.item.wrapping_mul(2_654_435_761),
            });
        }
        animating |= self.plat_ghosts(now, &mut draws);
        self.views.plat.draws = draws;
        animating
    }

    /// The character's feet in window coordinates.
    pub(super) fn plat_player_screen(&self) -> V2 {
        let b = self.views.plat.body;
        self.plat_to_screen(b.x * T, b.y * T)
    }

    /// Window position of level pixel `(x, y)`.
    pub(super) fn plat_to_screen(&self, x: f32, y: f32) -> V2 {
        let (cx, cy) = self.views.plat.cam.unwrap_or_default();
        let a = self.views.plat.area;
        v2(a.left() + (x - cx.round()) * self.views.plat.px, a.top() + (y - cy.round()) * self.views.plat.px)
    }

    /// Level pixel under window position `p`.
    pub(super) fn plat_from_screen(&self, p: V2) -> V2 {
        let (cx, cy) = self.views.plat.cam.unwrap_or_default();
        let a = self.views.plat.area;
        let k = self.views.plat.px.max(0.01);
        v2((p.x - a.left()) / k + cx.round(), (p.y - a.top()) / k + cy.round())
    }

    /// Starts the door transition towards `then` (at once with reduced motion).
    pub(super) fn plat_go(&mut self, then: Then, cx: &mut Context<Self>) {
        self.views.plat.auto = None;
        (self.views.plat.held, self.views.plat.pressed) = (0, 0);
        if crate::anim::transitions_off(&Shared::get(cx).settings) {
            return self.plat_then(then, cx);
        }
        self.views.plat.transition = Some((crate::anim::now(), then));
        cx.notify();
    }
}

/// A palette color as `0xFFRRGGBB`.
fn rgb(c: gpui::Rgba) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | b(c.r) << 16 | b(c.g) << 8 | b(c.b)
}
