//! One frame of the platformer view: the level follows the list, the character moves for the time since the last
//! frame, the camera follows with a look ahead, the level is drawn into a small image that the screen shows at a
//! whole multiple (in between only while the zoom glides) with crisp nearest-neighbor pixels, and the text (the zones' banners, the info bubble, the bars,
//! open panels) is drawn on top at the screen's own resolution. Frames are asked for only while something moves.

use super::art::{self, CharacterFrame, Theme};
use super::camera::LevelWindow;
use super::live::DropIn;
use super::player::PoseKind;
use super::render::{self, ObjDraw, ObjLook, Scene, WayOn};
use super::{Overlay, Plat, Stage};
use crate::model::{TILE_PX, ThemeId};
use crate::theme as tp;
use filemar_fs::time::Timestamp;
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_view::file_age::FileAge;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use gpui::{Bounds, Corners, Pixels, RenderImage, Window, px, size};
use std::sync::Arc;

const T: f32 = TILE_PX as f32;

/// What a frame is drawn with: the canvas, the background's buffers, the level image of the last frame (dropped from the atlas when the next
/// one replaces it), the view's area, window pixels per image pixel, the objects and houses drawn, the theme and the
/// load and content it was picked for.
#[derive(Default)]
pub(crate) struct PlatCanvas {
    pub(crate) canvas: render::Canvas,
    backdrop: super::backdrop::BackdropBuffers,
    image: Option<Arc<RenderImage>>,
    pub(crate) area: Rect,
    pub(crate) px: f32,
    /// Screen pixels per image pixel at the pixel-size setting's size, unzoomed.
    pub(crate) standard: f32,
    pub(crate) draws: Vec<render::ObjDraw>,
    pub(crate) house_draws: Vec<super::houses::HouseDraw>,
    pub(crate) theme: ThemeId,
    pub(crate) theme_for: Option<super::kind::ThemeFor>,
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
        self.sync(vcx);
        if let Some(first) = self.finds.update(vcx, &self.course, &self.exhibits) {
            self.act(vcx, super::act::Act::WarpTo(first), cx);
        }
        self.paint.pick_theme(vcx, self.course.seed, cx);
        self.watch.zones.update(&vcx.read(), cx);
        self.watch.scan(vcx);
        if !vcx.core.focus().is_focused(window) {
            self.player.release_keys();
        }
        self.player.run = window.modifiers().shift;
        self.step(vcx, now)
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
        let reduce = self.prefs.motion.transitions_off();
        self.sync(vcx);
        // The image: a whole multiple of its pixels fills the view (while the zoom glides, the size in between, and
        // one pixel more, as the image then starts up to a pixel outside the view).
        let scale = window.scale_factor();
        let lines = self.prefs.own.pixels.lines() as f32;
        self.paint.standard = (area.height() * scale / lines).floor().max(1.0);
        let k = self.camera.glide.multiple(self.camera.zoom, self.paint.standard, now, reduce);
        moving |= self.camera.glide.is_moving();
        let more = if self.camera.glide.is_moving() { 1.0 } else { 0.0 };
        let size_shown = v2((area.width() * scale / k).max(16.0), (area.height() * scale / k).max(16.0));
        let (w, h) = (size_shown.x.ceil() + more, size_shown.y.ceil() + more);
        self.paint.canvas.resize(w as usize, h as usize);
        self.paint.px = k / scale;
        let shown = LevelWindow { size: size_shown, px: self.paint.px };
        let width = self.course.level.width * T;
        moving |= self.camera.follow(shown, self.player.body, width, now, reduce);
        let mut draws = std::mem::take(&mut self.paint.draws);
        draws.clear();
        moving |= stage!(self).build_draws(&vcx.read(), now, reduce, self.screen.rang, &mut draws);
        moving |= self.watch.ghosts(now, vcx.core, &mut draws);
        let iris = self.camera.iris(vcx.is_loading(), now, reduce);
        moving |= iris.moving;
        let pose = self.player.pose.filter(|p| now - p.since < tp::POSE as f64);
        moving |= pose.is_some();
        let b = self.player.body;
        let frame = match pose.map(|p| p.kind) {
            Some(PoseKind::Tag) => CharacterFrame::Blinking,
            Some(PoseKind::Interact) => CharacterFrame::Interacting,
            None if !b.grounded() => CharacterFrame::InAir,
            None if b.vx().abs() > 0.5 => CharacterFrame::running(b.walked()),
            None => CharacterFrame::Standing,
        };
        let theme = Theme::on(self.paint.theme, self.course.ground);
        let tiles = art::art().tiles(self.paint.theme, self.course.ground);
        let more_parts = self.course.part.next(vcx.core.shown().view().len()).is_some();
        let way_on = if more_parts || self.watch.next_folder().is_some() { WayOn::Open } else { WayOn::None };
        moving |= self.exhibits.thumbnails(vcx, &draws, self.prefs.thumbnails, cx);
        let thumbs = std::mem::take(&mut self.exhibits.thumbs);
        let mut houses = std::mem::take(&mut self.paint.house_draws);
        stage!(self).house_draws(&vcx.read(), self.camera.cam.map_or(0.0, |c| c.x), w, &mut houses);
        let scene = Scene {
            level: &self.course.level,
            theme,
            tiles,
            cam: self.camera.image_corner(),
            parallax: if reduce { 0.0 } else { 1.0 },
            seed: self.course.seed,
            objects: &draws,
            bells: self.course.bells,
            houses: &houses,
            fanned: self.course.fanned_range(),
            thumbs: &thumbs,
            player: match &self.player.lifted {
                // Held by the pointer: the character hangs from it.
                Some(lifted) => stage!(self).level_point(lifted.at) + v2(0.0, tp::LIFT_HANG * T),
                None => v2(b.x() * T, b.y() * T),
            },
            frame,
            facing: b.facing(),
            carrying: !self.pack.carried.is_empty(),
            way_on,
            iris: iris.opening,
            accent: vcx.core.palette().accent.to_pixel(),
            time: now as f32,
        };
        render::render(&mut self.paint.canvas, &scene, &mut self.paint.backdrop);
        (self.paint.draws, self.paint.house_draws, self.exhibits.thumbs) = (draws, houses, thumbs);
        let image = self.paint.canvas.image();
        if let Some(old) = self.paint.image.replace(image.clone()) {
            let _ = window.drop_image(old);
        }
        let outside = (self.camera.corner() - self.camera.image_corner()) * self.paint.px;
        let origin = bounds.origin - gpui::point(px(outside.x), px(outside.y));
        let shown = Bounds { origin, size: size(px(w * self.paint.px), px(h * self.paint.px)) };
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let _ = window.paint_image_pixelated(shown, Corners::default(), image, 0);
        });
        let mut pt = Painter::new(window, cx);
        pt.clipped(area, |pt| {
            let stage = stage!(self);
            let r = vcx.read();
            stage.paint_banners(pt);
            stage.paint_labels(&r, pt);
            stage.paint_tag_marks(&r, pt);
            if matches!(self.screen.overlay, Overlay::None) && self.camera.transition.is_none() {
                stage.paint_bubble(&r, pt, !self.pack.carried.is_empty());
            }
            self.screen.paint_hud(&stage, &r, pt, self.pack.carried.len());
            self.screen.paint_overlay(&stage, &r, pt, self.pack.carried.files());
        });
        if moving {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl PlatCanvas {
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
        rang: Option<super::hud::Rang>,
        draws: &mut Vec<ObjDraw>,
    ) -> bool {
        let (cam_x, w) = (self.camera.cam.map_or(0.0, |c| c.x), self.paint.canvas.w as f32);
        let today = Timestamp::now();
        let mut animating = false;
        for (k, o) in self.course.level.objects_by_ix() {
            let (x, floor) = (o.spot.x * T, o.spot.y * T);
            if x + 3.0 * T < cam_x || x - 3.0 * T > cam_x + w {
                continue;
            }
            let it = vcx.core.listing().item(o.item);
            let look = ObjLook {
                tagged: self.exhibits.all_selected(vcx, o.item),
                at: self.course.at == Some(k),
                hidden: o.hidden,
                stack: o.count > 1,
                age: FileAge::of(it.modified, today),
                find: self.finds.mark(o.item),
            };
            let drop = if reduce { DropIn::LANDED } else { self.watch.drop_in(vcx, o.item, now) };
            animating |= drop.alpha < 1.0;
            let rung = rang
                .filter(|r| !reduce && vcx.core.content().resolve(r.item) == Some(o.item))
                .map(|r| (now - r.at) as f32);
            draws.push(ObjDraw {
                rung,
                item: o.item,
                exhibit: self.exhibit(vcx, o.item),
                size: o.class,
                x,
                y: floor - drop.above * T,
                floor,
                look,
                alpha: drop.alpha,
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
        let corner = self.camera.corner();
        let a = self.paint.area;
        v2(a.left() + (x - corner.x) * self.paint.px, a.top() + (y - corner.y) * self.paint.px)
    }

    /// Level pixel under window position `p`.
    pub(crate) fn level_point(&self, p: V2) -> V2 {
        let corner = self.camera.corner();
        let a = self.paint.area;
        let k = self.paint.px.max(0.01);
        v2((p.x - a.left()) / k + corner.x, (p.y - a.top()) / k + corner.y)
    }
}
