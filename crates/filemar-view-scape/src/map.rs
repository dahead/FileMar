//! The FSN view's overview map, as in the original's overview window: a panel in the view's top right corner with
//! every folder's platform seen from straight above and the wires between them (the far end at the top), the
//! search's matches, the current object and the camera with its view cone. A click flies to the platform under it
//! and selects it, or on empty ground turns nothing and looks at that spot; dragging moves the camera's view across
//! the map. The setting "Overview map" shows or hides it. The panel takes the pointer: nothing behind it is hovered
//! or picked.

use super::ground::{self, line_quad};
use super::paint::Frame;
use crate::model::FOV_Y;
use crate::model::P2;
use crate::model::{BlockId, Scene, Vec3};
use crate::model::{MapFrame, platform_at};
use crate::screen::pp;
use crate::theme::{self as sm, ScapeColors};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_view::view_cx::ViewRead;
use gpui::{MouseButton, Path, Pixels, point};

#[derive(Default)]
pub(super) struct MapState {
    /// The map as placed for the last paint (`None`: not shown).
    shown: Option<Placed>,
    /// A left button press on the panel.
    press: Option<MapPress>,
}

/// The map in a frame: the panel (window coordinates), the tree's area in it and how the ground maps onto that.
#[derive(Clone, Copy)]
struct Placed {
    panel: Rect,
    inner: Rect,
    frame: MapFrame,
}

/// A left button held down on the panel: the pointer's last place and its travel since the press (pixels).
#[derive(Clone, Copy)]
struct MapPress {
    last: V2,
    moved: f32,
}

/// What a move of the pointer is to the map.
pub(super) enum MapDrag {
    /// Nothing: no press on the map is held.
    NotMine,
    /// The map's, not yet past the drag threshold.
    Pending,
    /// A drag: the camera looks at this ground spot.
    Look(Vec3),
}

/// What a release on the map does.
pub(super) enum MapUp {
    /// It was not the map's.
    Not,
    /// The map took it, nothing more happens.
    Taken,
    /// A click on platform block `b`: it is selected and flown to.
    Platform(BlockId),
    /// A click on empty ground: the camera looks at that spot.
    Look(Vec3),
}

impl MapState {
    /// Places the map of `scene` for a frame of the view's area `area` (`on`: the FSN view shows it; hidden too when
    /// the view is too small for it).
    pub(super) fn layout(&mut self, on: bool, scene: &Scene, area: Rect) {
        let max = sm::MAP_MAX.min(area.width().min(area.height()) * sm::MAP_SHARE) - 2.0 * sm::MAP_PAD;
        let frame = on.then(|| MapFrame::fit(scene, max, sm::MAP_MIN_SIDE)).flatten();
        self.shown = frame.filter(|_| max >= sm::MAP_MIN_SIDE).map(|f| {
            let size = v2(f.size()[0], f.size()[1]);
            let min = v2(area.right() - sm::MAP_MARGIN - size.x - 2.0 * sm::MAP_PAD, area.top() + sm::MAP_MARGIN);
            let panel = Rect::from_min_size(min, size + v2(2.0, 2.0) * sm::MAP_PAD);
            Placed { panel, inner: Rect::from_min_size(min + v2(sm::MAP_PAD, sm::MAP_PAD), size), frame: f }
        });
    }

    /// Whether the window point `p` is over the map.
    pub(super) fn contains(&self, p: V2) -> bool {
        self.shown.is_some_and(|s| s.panel.contains(p))
    }

    /// A button went down at `p`; returns whether the map took it (the left button starts a click or a drag).
    pub(super) fn down(&mut self, button: MouseButton, p: V2) -> bool {
        if !self.contains(p) {
            return false;
        }
        if button == MouseButton::Left {
            self.press = Some(MapPress { last: p, moved: 0.0 });
        }
        true
    }

    /// The pointer moved to `p` with `pressed` held.
    pub(super) fn drag(&mut self, p: V2, pressed: Option<MouseButton>) -> MapDrag {
        let Some(press) = self.press else { return MapDrag::NotMine };
        if pressed != Some(MouseButton::Left) {
            self.press = None;
            return MapDrag::NotMine;
        }
        let moved = press.moved + (p.x - press.last.x).abs() + (p.y - press.last.y).abs();
        self.press = Some(MapPress { last: p, moved });
        match self.ground(p).filter(|_| moved >= sm::DRAG_THRESHOLD) {
            Some(spot) => MapDrag::Look(spot),
            None => MapDrag::Pending,
        }
    }

    /// A button went up at `p` over `scene` (`current`: the scene is the one of the list as it is now). A click
    /// names the platform under it, or the spot to look at.
    pub(super) fn up(&mut self, button: MouseButton, p: V2, scene: &Scene, current: bool) -> MapUp {
        if button != MouseButton::Left {
            return if self.contains(p) { MapUp::Taken } else { MapUp::Not };
        }
        let Some(press) = self.press.take() else { return MapUp::Not };
        let Some(Placed { frame, .. }) = self.shown.filter(|_| press.moved < sm::DRAG_THRESHOLD) else {
            return MapUp::Taken;
        };
        let Some(spot) = self.ground(p) else { return MapUp::Taken };
        // A scene older than the view would name other items; the next frame builds the current one.
        match platform_at(scene, spot, sm::MAP_HIT_PIXELS / frame.scale()).filter(|_| current) {
            Some(b) => MapUp::Platform(b),
            None => MapUp::Look(spot),
        }
    }

    /// The ground point under window point `p`, kept within the map.
    fn ground(&self, p: V2) -> Option<Vec3> {
        let Placed { inner, frame, .. } = self.shown?;
        let m = [(p.x - inner.left()).clamp(0.0, inner.width()), (p.y - inner.top()).clamp(0.0, inner.height())];
        Some(frame.to_ground(m))
    }
}

impl Frame<'_> {
    pub(super) fn paint_map(&self, vcx: &ViewRead<'_>, pt: &mut Painter, c: &ScapeColors) {
        let Some(Placed { panel, inner, frame }) = self.fsn.map.shown else { return };
        pt.rect(panel, sm::MAP_RADIUS, c.map_bg);
        pt.stroke(panel, sm::MAP_RADIUS, 1.0, c.map_rim);
        let at = |p: Vec3| -> P2 {
            let m = frame.to_map(p);
            [inner.left() + m[0], inner.top() + m[1]]
        };
        let scene = &self.stage.scene;
        pt.clipped(panel, |pt| {
            let window = &mut *pt.window;
            let mut wires = None;
            for (a, b) in scene.links().iter().map(|l| (l.a, l.b)).chain(scene.stubs().iter().map(|s| (s.a, s.b))) {
                line_quad(&mut wires, at(a), at(b), sm::MAP_LINE);
            }
            ground::paint(window, wires, c.map_link);
            let (mut bright, mut faded) = (None, None);
            for g in scene.groups() {
                let a = &scene[g.platform].aabb;
                let path = if self.fx.beams.faded(g.platform) { &mut faded } else { &mut bright };
                square(path, at(a.min), at(a.max), sm::MAP_PLATFORM_MIN);
            }
            ground::paint(window, faded, c.map_faded);
            ground::paint(window, bright, c.map_platform);
            let mut matches = None;
            for &b in &self.fx.beams.blocks {
                let center = at(scene[b].aabb.center());
                square(&mut matches, center, center, sm::MAP_MATCH);
            }
            ground::paint(window, matches, c.beam);
            self.paint_map_camera(window, at, c);
        });
        if let Some(block) = scene.block(self.current(vcx)) {
            let (lo, hi) = (at(block.aabb.min), at(block.aabb.max));
            let r = Rect::from_two_pos(v2(lo[0], lo[1]), v2(hi[0], hi[1]));
            let size = v2(r.width().max(sm::MAP_CURRENT), r.height().max(sm::MAP_CURRENT));
            let r = Rect::from_center_size(r.center(), size);
            pt.stroke(r, 1.0, sm::MAP_CURRENT_WIDTH, c.accent);
        }
    }

    /// The camera on the map: its view cone on the ground (as wide as the view) and its place.
    fn paint_map_camera(&self, window: &mut gpui::Window, at: impl Fn(Vec3) -> P2, c: &ScapeColors) {
        let camera = &self.rig.camera;
        let a = self.paint.area;
        let aspect = if a.height() > 0.0 { a.width() / a.height() } else { 1.0 };
        let half = ((FOV_Y * 0.5).tan() * aspect).atan();
        let (forward, right) = (camera.flat_forward(), camera.right());
        let side = |s: f32| camera.pos + (forward * half.cos() + right * (s * half.sin())) * sm::MAP_VIEW_LENGTH;
        let [o, l, r] = [at(camera.pos), at(side(-1.0)), at(side(1.0))];
        let mut cone = Path::new(pp(o));
        cone.line_to(pp(l));
        cone.line_to(pp(r));
        window.paint_path(cone, c.map_view);
        let mut dot = None;
        square(&mut dot, o, o, sm::MAP_CAMERA);
        ground::paint(window, dot, c.accent);
    }
}

/// Adds the rectangle spanned by `a` and `b`, at least `min` pixels on each side around its center, to `path`.
fn square(path: &mut Option<Path<Pixels>>, a: P2, b: P2, min: f32) {
    let (cx, cy) = ((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
    let (hw, hh) = (((b[0] - a[0]).abs()).max(min) * 0.5, ((b[1] - a[1]).abs()).max(min) * 0.5);
    let c = [[cx - hw, cy - hh], [cx + hw, cy - hh], [cx + hw, cy + hh], [cx - hw, cy + hh]].map(pp);
    let path = path.get_or_insert_with(|| Path::new(c[0]));
    let solid = (point(0.0, 1.0), point(0.0, 1.0), point(0.0, 1.0));
    path.push_triangle((c[0], c[1], c[2]), solid);
    path.push_triangle((c[0], c[2], c[3]), solid);
}
