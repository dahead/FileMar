//! One frame of the platformer view: the level follows the list, the character moves for the time since the last
//! frame, the camera follows with a look ahead, the level is drawn into a small image that the screen shows at a
//! whole multiple (in between only while the zoom glides) with crisp nearest-neighbor pixels, and the text (the
//! zones' signs, the folders' names, the plate over what the character stands at, the bars, open panels) is drawn on
//! top at the screen's own resolution. Frames are asked for only while something moves.

use super::art::{CharacterFrame, Look};
use super::camera::{Extent, LevelWindow};
use super::live::DropIn;
use super::platforms::PlatformDraw;
use super::player::PoseKind;
use super::render::{self, ObjDraw, ObjLook, Scene};
use super::search_dog::Search;
use super::zone_tint::ZoneTint;
use super::{Overlay, Plat, Stage};
use crate::model::{Daylight, FILE_W, PlatPixels, Spot, Storeys, TILE_PX, ThemeId, World};
use crate::theme as tp;
use filemar_fs::time::Timestamp;
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_view::file_age::FileAge;
use filemar_view::icon::Entrance;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use gpui::{Bounds, Corners, Pixels, RenderImage, Window, px, size};
use std::sync::Arc;

const T: f32 = TILE_PX as f32;

/// What a frame is drawn with: the canvas, the background's buffers, the level image of the last frame (dropped from
/// the atlas when the next one replaces it), the view's area, window pixels per image pixel, the objects, openings
/// and platforms drawn, the theme, the load and content it was picked for, its look, and when the view repaints by
/// itself for the sky.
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
    pub(crate) opening_draws: Vec<super::openings::OpeningDraw>,
    pub(crate) platform_draws: Vec<super::platforms::PlatformDraw>,
    pub(crate) theme: ThemeId,
    pub(crate) theme_for: Option<super::kind::ThemeFor>,
    look: Option<Look>,
    sky_due: Option<f64>,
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
        self.paint.standard = standard_multiple(area, window.scale_factor(), self.prefs.own.pixels);
        self.course.arrangement.storeys = storeys_in(area, window.scale_factor(), self.paint.standard);
        self.sync(vcx);
        if let Some(search) = self.finds.update(vcx, &self.course, &self.exhibits) {
            self.dog.search_anew();
            if let Some(first) = search.first {
                self.act(vcx, super::act::Act::WarpTo(first), cx);
            }
        }
        self.paint.pick_theme(vcx, self.course.seed, cx);
        self.course.world = vcx.core.place().map_or(World::default(), |p| super::depth::world_of(p, vcx.host(), cx));
        self.last_opened.update(&vcx.read(), cx);
        self.watch.zones.update(&vcx.read(), cx);
        self.watch.scan(vcx);
        if !vcx.core.focus().is_focused(window) {
            self.player.release_keys();
        }
        self.player.run = window.modifiers().shift;
        let moving = self.step(vcx, now);
        moving | self.move_dog(vcx, now)
    }

    /// Moves the search dog on to the frame at `now`; returns whether the next frame moves on.
    fn move_dog(&mut self, vcx: &mut ViewMut<'_>, now: f64) -> bool {
        if self.camera.transition.is_some() {
            return false;
        }
        let search = Search {
            course: &self.course,
            finds: &self.finds,
            character: &self.player.body,
            picture: self.dog_picture(),
            pace: self.prefs.pace(),
        };
        self.dog.follow(vcx, &search, now, &mut self.puffs)
    }

    /// The part of the level the last frame showed between the bars (tiles), as far as the dog is wholly in it there;
    /// `None`: the camera is about to jump.
    fn dog_picture(&self) -> Option<Rect> {
        let (cam, px) = (self.camera.cam?, self.paint.px.max(0.01));
        let (w, h) = (self.paint.canvas.w as f32, self.paint.canvas.h as f32);
        // It may stop a tile short of its place at the edge.
        let side = 2.0 * super::art::DOG_W as f32;
        let min = v2(cam.x + side, cam.y + tp::HUD_HEIGHT / px + super::art::DOG_H as f32);
        let max = v2(cam.x + w - side, cam.y + h - tp::BOTTOM_HEIGHT / px);
        Some(Rect::from_min_max(min * (1.0 / T), max * (1.0 / T)))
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
        let k = self.camera.glide.multiple(self.camera.zoom, self.paint.standard, now, reduce);
        moving |= self.camera.glide.is_moving();
        let more = if self.camera.glide.is_moving() { 1.0 } else { 0.0 };
        let size_shown = v2((area.width() * scale / k).max(16.0), (area.height() * scale / k).max(16.0));
        let (w, h) = (size_shown.x.ceil() + more, size_shown.y.ceil() + more);
        self.paint.canvas.resize(w as usize, h as usize);
        self.paint.px = k / scale;
        let shown = LevelWindow { size: size_shown, px: self.paint.px };
        let extent = Extent::of(&self.course.level);
        // A level just come to has its cabins in place.
        let at_once = reduce || self.camera.cam.is_none();
        moving |= self.cabins.follow(&self.course.level, &self.player.body, now, at_once);
        moving |= self.camera.follow(shown, self.player.body, extent, now, reduce);
        moving |= self.flights.tick(now);
        moving |= self.puffs.tick(now);
        moving |= self.landings.tick(now);
        let mut draws = std::mem::take(&mut self.paint.draws);
        draws.clear();
        moving |= stage!(self).build_draws(&vcx.read(), now, reduce, &mut draws);
        moving |= self.watch.ghosts(now, vcx.core, &mut draws);
        let iris = self.camera.iris(vcx.is_loading(), now, reduce);
        moving |= iris.moving;
        let pose = self.player.pose.filter(|p| now - p.since < tp::POSE as f64);
        moving |= pose.is_some();
        let b = self.player.body;
        let frame = match pose.map(|p| p.kind) {
            Some(PoseKind::Tag) => CharacterFrame::Blinking,
            Some(PoseKind::Interact) => CharacterFrame::Interacting,
            None if b.airborne() => CharacterFrame::InAir,
            None if b.vx().abs() > 0.5 => CharacterFrame::running(b.walked()),
            None => CharacterFrame::Standing,
        };
        let look = Look::fitting(self.paint.look.take(), self.paint.theme, self.course.world);
        let light = Daylight::at(chrono::Local::now().time());
        if look.theme.open_sky() {
            self.paint.follow_sky(vcx, light, now);
        }
        let entrance = Entrance::new(vcx.core.content().icon_reveal(), now, self.prefs.motion);
        let entrance = self.prefs.thumbnails.shown().then_some(entrance);
        if let Some(entrance) = entrance {
            moving |= self.exhibits.thumbnails(vcx, &draws, entrance, cx);
        }
        let thumbs = std::mem::take(&mut self.exhibits.thumbs);
        let mut openings = std::mem::take(&mut self.paint.opening_draws);
        let mut platforms = std::mem::take(&mut self.paint.platform_draws);
        stage!(self).opening_draws(&vcx.read(), &mut openings);
        stage!(self).platform_draws(&vcx.read(), &mut platforms);
        let feet = stage!(self).feet_shown(&vcx.read());
        let scene = Scene {
            entrance,
            level: &self.course.level,
            theme: look.theme.lit(light),
            tiles: &look.tiles,
            cam: self.camera.image_corner(),
            parallax: if reduce { 0.0 } else { 1.0 },
            seed: self.course.seed,
            objects: &draws,
            openings: &openings,
            platforms: &platforms,
            cabins: &self.cabins,
            thumbs: &thumbs,
            player: match &self.player.lifted {
                // Held by the pointer: the character hangs from it.
                Some(lifted) => stage!(self).level_point(lifted.at) + v2(0.0, tp::LIFT_HANG * T),
                None => feet,
            },
            frame,
            facing: b.facing(),
            carrying: !self.pack.carried.is_empty(),
            launched: b.launched(),
            squash: if b.grounded() { self.landings.squash() } else { v2(1.0, 1.0) },
            dog: self.dog.draw(self.prefs.pace()),
            puffs: &self.puffs,
            iris: iris.opening,
            accent: vcx.core.palette().accent.to_pixel(),
            time: now as f32,
        };
        render::render(&mut self.paint.canvas, &scene, &mut self.paint.backdrop);
        (self.paint.draws, self.exhibits.thumbs) = (draws, thumbs);
        (self.paint.opening_draws, self.paint.platform_draws) = (openings, platforms);
        self.paint.look = Some(look);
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
            stage.paint_signs(pt);
            stage.paint_labels(&r, pt);
            stage.paint_marks(&r, pt);
            stage.paint_bark(&r, pt);
            if matches!(self.screen.overlay, Overlay::None) && self.camera.transition.is_none() {
                stage.paint_name(&r, pt);
            }
            self.screen.paint_hud(&stage, &r, pt, self.pack.carried.len());
            self.screen.paint_overlay(&stage, &r, pt, self.pack.carried.files());
        });
        if moving {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

/// Screen pixels per image pixel in a view over `area` with pixels as large as `pixels` says, unzoomed.
fn standard_multiple(area: Rect, scale: f32, pixels: PlatPixels) -> f32 {
    (area.height() * scale / pixels.lines() as f32).floor().max(1.0)
}

/// The storeys that fit a view over `area` between its bars at the unzoomed size `standard`, with a tile of ground.
fn storeys_in(area: Rect, scale: f32, standard: f32) -> Storeys {
    let free = area.height() - tp::HUD_HEIGHT - tp::BOTTOM_HEIGHT;
    Storeys::fitting(free * scale / standard / T - 1.0)
}

impl PlatCanvas {
    /// The view is not shown: the last image leaves the atlas.
    pub(crate) fn release(&mut self, window: &mut Window) {
        if let Some(old) = self.image.take() {
            let _ = window.drop_image(old);
        }
    }

    /// Has the view repaint by itself, at `now`, when the sky in `light` changes: once at a time, whatever it paints
    /// until then.
    fn follow_sky(&mut self, vcx: &mut ViewMut<'_>, light: Daylight, now: f64) {
        if self.sky_due.is_none_or(|due| now >= due) {
            self.sky_due = Some(now + light.lasts().as_secs_f64());
            vcx.repaint_after(light.lasts());
        }
    }

    /// Where the rename field shows: over the object the character stands at, `height` high.
    pub(crate) fn field_rect(&self, height: f32) -> Rect {
        let a = self.area;
        let w = tp::FIELD_W.min(a.width() - 32.0);
        let top = a.top() + tp::HUD_HEIGHT + 12.0;
        Rect::from_min_size(v2(a.center().x - w / 2.0, top), v2(w, height))
    }
}

impl Stage<'_> {
    /// The objects in view as drawn this frame into `draws`;
    /// returns whether one of them is still animating.
    fn build_draws(&self, vcx: &ViewRead<'_>, now: f64, reduce: bool, draws: &mut Vec<ObjDraw>) -> bool {
        let today = Timestamp::now();
        let mut animating = false;
        let opened_last = self.last_opened.item().map(|item| self.exhibits.shown_as(vcx, item));
        for (target, o) in self.course.level.objects_by_target() {
            let spot = self.flights.shown(vcx, o.item, o.spot);
            if !self.in_view(spot.x, FILE_W) {
                continue;
            }
            let it = vcx.core.listing().item(o.item);
            let look = ObjLook {
                tagged: self.exhibits.all_selected(vcx, o.item),
                at: self.is_at(target),
                hidden: o.hidden,
                stack: o.count > 1,
                age: FileAge::of(it.modified, today),
                find: self.finds.mark(o.item),
                opened_last: opened_last == Some(o.item),
            };
            let drop = if reduce { DropIn::LANDED } else { self.watch.drop_in(vcx, o.item, now) };
            animating |= drop.alpha < 1.0;
            draws.push(ObjDraw {
                item: o.item,
                exhibit: self.exhibit(vcx, o.item),
                x: spot.x * T,
                y: (spot.y - drop.above) * T + self.landings.give(o.spot),
                ceiling: self.course.level.floor_over(o.spot).map(|y| y * T),
                look,
                alpha: drop.alpha,
                seed: o.item.as_u32().wrapping_mul(2_654_435_761),
            });
        }
        animating
    }

    /// The platforms in view this frame, put into `out`.
    fn platform_draws(&self, vcx: &ViewRead<'_>, out: &mut Vec<PlatformDraw>) {
        out.clear();
        for p in self.course.level.platforms.iter().filter(|p| p.floats()) {
            if self.in_view(f32::midpoint(p.span.x0, p.span.x1), p.span.x1 - p.span.x0) {
                let (tint, grown) = (ZoneTint::of(p.zone), self.flights.grown(vcx, p));
                let top = p.y * T + self.landings.give(Spot { x: p.span.x0, y: p.y });
                out.push(PlatformDraw { x0: p.span.x0 * T, x1: p.span.x1 * T, top, tint, grown });
            }
        }
    }

    /// Where the character's feet show (level pixels): with the symbol it stands at while that flies to a new place.
    fn feet_shown(&self, vcx: &ViewRead<'_>) -> V2 {
        let feet = self.player.body.spot();
        let at = self.course.level_items(vcx).and_then(|l| l.placed(self.course.at?));
        let shift = at.map_or(V2::default(), |t| {
            let shown = self.flights.shown(vcx, t.item, t.spot);
            v2(shown.x - t.spot.x, shown.y - t.spot.y)
        });
        v2((feet.x + shift.x) * T, (feet.y + shift.y) * T + self.landings.give(feet))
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
