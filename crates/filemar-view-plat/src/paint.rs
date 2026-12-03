//! One frame of the platformer view: the level follows the list, the character moves for the time since the last
//! frame, the camera follows with a look ahead, the level is drawn into a small image that the screen shows at a
//! whole multiple with crisp nearest-neighbor pixels, and the text (names, signposts, the info bubble, the bars,
//! open panels) is drawn on top at the screen's own resolution. Frames are asked for only while something moves.

use super::art::{self, IN_AIR, INTERACTING, RUNNING, STANDING};
use super::render::{self, AT, HIDDEN, OLD, ObjDraw, RECENT, STACK, Scene, TAGGED, WayOn};
use super::{Overlay, Plat, Stage};
use crate::model::TILE_PX;
use crate::theme as tp;
use filemar_fs::time::Timestamp;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_view::core::ItemRef;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use gpui::{Bounds, Corners, Pixels, RenderImage, Window, px, size};
use std::sync::Arc;

const T: f32 = TILE_PX as f32;

/// What a frame is drawn with: the canvas, the level image of the last frame (dropped from the atlas when the next
/// one replaces it), the view's area, window pixels per image pixel, the objects and houses drawn, the theme and the
/// load and content it was picked for.
#[derive(Default)]
pub(crate) struct PlatCanvas {
    pub(crate) canvas: render::Canvas,
    image: Option<Arc<RenderImage>>,
    pub(crate) area: Rect,
    pub(crate) px: f32,
    pub(crate) draws: Vec<render::ObjDraw>,
    pub(crate) house_draws: Vec<super::houses::HouseDraw>,
    pub(crate) theme: usize,
    pub(crate) theme_for: Option<(u64, u64)>,
}

impl Plat {
    /// The first part of a frame at time `now`: follows the list and moves the character. Runs in a view call of
    /// its own, so what a move leads to (a door taken to another folder) has happened when [`Self::paint_frame`] draws
    /// the frame; returns whether the next frame moves on.
    pub(super) fn advance_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        (bounds, now): (Bounds<Pixels>, f64),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let area = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        self.paint.area = area;
        self.sync(vcx, cx);
        self.paint.pick_theme(vcx, self.course.seed, cx);
        self.watch.groups(&vcx.read());
        self.watch.scan(vcx);
        if !vcx.core.focus().is_focused(window) {
            self.player.release_keys();
        }
        self.player.run = window.modifiers().shift;
        self.step(vcx, now, cx)
    }

    /// Draws the frame [`Self::advance_frame`] moved on (`moving`: the next frame moves on).
    pub(super) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        (bounds, now, mut moving): (Bounds<Pixels>, f64, bool),
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        let reduce = filemar_ui_base::anim::transitions_off(vcx.host().settings(cx));
        self.sync(vcx, cx);
        // The image: a whole multiple of its pixels fills the view.
        let scale = window.scale_factor();
        let lines = super::PREFS.get(&vcx.host().settings(cx).views).pixels.lines() as f32;
        let k = (area.height() * scale / lines).floor().max(1.0);
        let (w, h) = ((area.width() * scale / k).ceil().max(16.0), (area.height() * scale / k).ceil().max(16.0));
        self.paint.canvas.resize(w as usize, h as usize);
        self.paint.px = k / scale;
        let (cw, ch) = (self.paint.canvas.w as f32, self.paint.canvas.h as f32);
        let width = self.course.level.width * T;
        moving |= self.camera.follow((cw, ch), self.paint.px, self.player.body, width, now, reduce);
        let mut draws = std::mem::take(&mut self.paint.draws);
        draws.clear();
        moving |= stage!(self).build_draws(&vcx.read(), now, reduce, self.screen.rang, &mut draws);
        moving |= self.watch.ghosts(now, vcx.core, &mut draws);
        let (iris, closing) = self.camera.iris(vcx.is_loading(), now, reduce);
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
        let way_on = if self.course.part + 1 < super::parts(&vcx.read()) || self.watch.next_folder().is_some() {
            WayOn::Open
        } else {
            WayOn::None
        };
        moving |= self.exhibits.thumbnails(vcx, &draws, cx);
        let thumbs = std::mem::take(&mut self.exhibits.thumbs);
        let mut houses = std::mem::take(&mut self.paint.house_draws);
        stage!(self).house_draws(&vcx.read(), self.camera.cam.map_or(0.0, |c| c.0), w, &mut houses);
        let scene = Scene {
            level: &self.course.level,
            theme,
            tiles,
            cam: self.camera.cam.unwrap_or_default(),
            parallax: if reduce { 0.0 } else { 1.0 },
            seed: self.course.seed,
            objects: &draws,
            houses: &houses,
            fanned: self.course.fanned_range(),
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
        let image = self.paint.upload();
        if let Some(old) = self.paint.image.replace(image.clone()) {
            let _ = window.drop_image(old);
        }
        let shown = Bounds { origin: bounds.origin, size: size(px(w * self.paint.px), px(h * self.paint.px)) };
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let _ = window.paint_image_pixelated(shown, Corners::default(), image, 0);
        });
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            let stage = stage!(self);
            let r = vcx.read();
            stage.paint_labels(&r, pt);
            if matches!(self.screen.overlay, Overlay::None) && self.camera.transition.is_none() {
                stage.paint_bubble(&r, pt, !self.pack.carried.is_empty());
            }
            self.screen.paint_hud(&stage, &r, pt, self.pack.carried.len());
            self.screen.paint_overlay(&stage, &r, pt, &self.pack.carried);
        });
        if moving {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl PlatCanvas {
    /// The level image as a GPUI image.
    fn upload(&self) -> Arc<RenderImage> {
        let c = &self.canvas;
        let buffer = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.bgra())
            .unwrap_or_else(|| image::RgbaImage::new(c.w as u32, c.h as u32));
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
    }

    /// The view is not shown: the last image leaves the atlas.
    pub(crate) fn release(&mut self, window: &mut Window) {
        if let Some(old) = self.image.take() {
            let _ = window.drop_image(old);
        }
    }

    /// Where the rename field shows: over the object the character stands at, `height` high.
    pub(crate) fn field_rect(&self, height: f32) -> Rect {
        let a = self.area;
        let w = tp::BUBBLE_W.min(a.width() - 32.0);
        let top = a.top() + tp::HUD_HEIGHT + 12.0;
        Rect::from_min_size(v2(a.center().x - w / 2.0, top), v2(w, height))
    }
}

impl Stage<'_> {
    /// The objects in view as drawn this frame into `draws` (`rang`: the bell rung last and when); returns whether
    /// one of them is still animating.
    fn build_draws(
        &self,
        vcx: &ViewRead<'_>,
        now: f64,
        reduce: bool,
        rang: Option<(ItemRef, f64)>,
        draws: &mut Vec<ObjDraw>,
    ) -> bool {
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
            if self.exhibits.all_selected(vcx, o.item) {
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
            let age = today - it.modified.map_or(0, Timestamp::unix);
            if (0..tp::RECENT_SECS).contains(&age) {
                look |= RECENT;
            } else if age > tp::OLD_SECS {
                look |= OLD;
            }
            let pic = self.pic(vcx, o.item);
            let (drop, alpha) = if reduce { (0.0, 1.0) } else { self.watch.drop_in(vcx, o.item, now) };
            animating |= alpha < 1.0;
            let ring = match rang {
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
        animating
    }

    /// The character's feet in window coordinates.
    pub(crate) fn player_screen(&self) -> V2 {
        let b = self.player.body;
        self.screen_at(b.x() * T, b.y() * T)
    }

    /// Window position of level pixel `(x, y)`.
    pub(crate) fn screen_at(&self, x: f32, y: f32) -> V2 {
        let (cx, cy) = self.camera.cam.unwrap_or_default();
        let a = self.paint.area;
        v2(a.left() + (x - cx.round()) * self.paint.px, a.top() + (y - cy.round()) * self.paint.px)
    }

    /// Level pixel under window position `p`.
    pub(crate) fn level_point(&self, p: V2) -> V2 {
        let (cx, cy) = self.camera.cam.unwrap_or_default();
        let a = self.paint.area;
        let k = self.paint.px.max(0.01);
        v2((p.x - a.left()) / k + cx.round(), (p.y - a.top()) / k + cy.round())
    }
}

/// A palette color as `0xFFRRGGBB`.
fn rgb(c: gpui::Rgba) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | b(c.r) << 16 | b(c.g) << 8 | b(c.b)
}
