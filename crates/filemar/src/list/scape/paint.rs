//! One frame of the landscape: sky and ground, then in GPUI layers the ground grid and links (one path each) and
//! the platforms, then the files back to front – near ones as one path of triangles per side (no tessellation),
//! small far ones as two rectangles – and last the labels and the information panel.

use super::super::FileList;
use super::super::format;
use super::super::geom::{Rect, v2};
use super::super::text::{Painter, Size, faded};
use crate::theme::mix;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::i18n::t;
use filemar_core::scape::camera::Camera;
use filemar_core::scape::math::{Vec3, vec3};
use filemar_core::scape::project::{P2, Poly, Projector, Side, faces};
use filemar_core::scape::scene::{Look, Owner};
use filemar_core::scape::view;
use gpui::{
    BorderStyle, Bounds, Context, Edges, Hitbox, Path, Pixels, Rgba, Window, linear_color_stop, linear_gradient, point,
    px,
};

const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
/// Labels wider than this are shortened in the middle.
const LABEL_MAX: f32 = 260.0;
const PAD: f32 = 4.0;

impl FileList {
    pub(in crate::list) fn paint_landscape(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let area = Rect::from_bounds(bounds);
        (self.scape.area, self.body, self.origin) = (area, area, area.min);
        self.scape_sync(cx);
        let moving = self.scape_tick(window.modifiers().shift);
        let over = hitbox.is_hovered(window);
        if !over {
            self.scape.hovered = None;
        } else if moving {
            // The landscape moves under a resting pointer.
            self.scape.hovered = self.scape_pick(self.pointer.pos);
        }
        let colors = ScapeColors::new(self.palette);
        let pr = self.scape.projector();
        let budget = if crate::anim::software_rendering() { sm::BLOCK_BUDGET_SOFTWARE } else { sm::BLOCK_BUDGET };
        let mut visible = std::mem::take(&mut self.scape.visible);
        let mut labels = std::mem::take(&mut self.scape.labels);
        view::visible(&self.scape.scene, &pr, sm::DRAW_DISTANCE, budget, &mut visible);
        let camera = self.scape.camera;
        let mut painter = Painter::new(window, cx);
        painter.clipped(area, |pt| {
            sky_and_ground(pt, &pr, &camera, area, &colors);
            // Geometry in layers: inside one, GPUI keeps the painting order without working out overlaps one by one
            // (most of a primitive's cost), but paints all its rectangles before its paths. So the ground's lines and
            // the platforms come first, then the files: small (far) ones as rectangles under the near ones' paths.
            let platforms = visible.partition_point(|v| self.scape.scene.blocks[v.0 as usize].is_platform());
            pt.window.paint_layer(area.bounds(), |window| {
                grid(window, &pr, &camera, &colors);
                let mut path = None;
                for l in &self.scape.scene.links {
                    if let Some((a, b)) = pr.segment(l[0], l[1]) {
                        line_quad(&mut path, a, b, 2.0);
                    }
                }
                paint(window, path, colors.link);
                self.paint_blocks(window, &pr, &visible[..platforms], &colors);
            });
            pt.window.paint_layer(area.bounds(), |window| {
                self.paint_blocks(window, &pr, &visible[platforms..], &colors);
            });
            self.paint_labels(pt, &pr, &visible, &mut labels, &colors);
            self.paint_info(pt, area, &colors);
        });
        (self.scape.visible, self.scape.labels) = (visible, labels);
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    fn paint_blocks(&self, window: &mut Window, pr: &Projector, visible: &[(u32, f32)], c: &ScapeColors) {
        let eye = pr.eye();
        let mut poly = Poly::default();
        let focus = if self.keyboard_focus { self.sel.cursor } else { None };
        for &(b, dist) in visible {
            let block = &self.scape.scene.blocks[b as usize];
            let (selected, focused, faded_out) = match block.owner {
                Owner::Row(row) => {
                    let item = self.view[row as usize];
                    let it = self.listing.item(item as usize);
                    (self.sel.is_selected(item), focus == Some(item), self.fade(item, it) < 1.0)
                }
                _ => (false, false, false),
            };
            let mut base = match block.look {
                Look::Platform { read: true } => c.platform,
                Look::Platform { read: false } => c.platform_unread,
                Look::File(class) => c.file(class),
            };
            if selected {
                base = mix(base, c.accent, 0.6);
            }
            if self.scape.hovered == Some(b) {
                base = mix(base, WHITE, 0.2);
            }
            if faded_out {
                base = mix(base, c.horizon, 0.45);
            }
            // A small block is two rectangles (its body and its top) instead of three sides: at a few pixels the
            // shapes look the same, and rectangles cost GPUI a fraction of a path.
            let marked = selected || focused || self.scape.hovered == Some(b);
            if !marked
                && !block.is_platform()
                && pr.pixels(block.aabb.radius() * 2.0, dist) < sm::DETAIL_PIXELS
                && pr.outline(&block.aabb, &mut poly)
            {
                let side = sm::fog(sm::shade(base, sm::side_light(Side::Front)), c.horizon, dist);
                let body = bounding(poly.points());
                let (lo, hi) = (block.aabb.min, block.aabb.max);
                let top =
                    [vec3(lo.x, hi.y, lo.z), vec3(hi.x, hi.y, lo.z), vec3(hi.x, hi.y, hi.z), vec3(lo.x, hi.y, hi.z)];
                // The top is the body's upper border: one primitive per block instead of two (the overview of a
                // large folder is thousands of them, and GPUI's cost is per primitive).
                let top_h = if eye.y > hi.y && pr.polygon(&top, &mut poly) {
                    (bounding(poly.points()).bottom() - body.top()).clamp(0.0, body.height())
                } else {
                    0.0
                };
                let edges = Edges { top: px(top_h), ..Edges::default() };
                let top_color = sm::fog(base, c.horizon, dist);
                window.paint_quad(gpui::quad(body.bounds(), px(0.0), side, edges, top_color, BorderStyle::Solid));
                continue;
            }
            faces(&block.aabb, eye, |quad, side| {
                if !pr.polygon(&quad, &mut poly) {
                    return;
                }
                fill(window, poly.points(), sm::fog(sm::shade(base, sm::side_light(side)), c.horizon, dist));
                if selected || focused {
                    outline(window, poly.points(), if focused { 2.0 } else { 1.0 }, c.accent);
                }
            });
        }
    }

    /// Labels of the nearest platforms and files (and always of the hovered, selected and focused items), far ones
    /// first so near ones stay readable.
    fn paint_labels(
        &self,
        pt: &mut Painter,
        pr: &Projector,
        visible: &[(u32, f32)],
        labels: &mut Vec<(u32, f32)>,
        c: &ScapeColors,
    ) {
        labels.clear();
        let mut files = 0;
        for &(b, dist) in visible.iter().rev() {
            let block = &self.scape.scene.blocks[b as usize];
            let marked = self.scape.hovered == Some(b)
                || block.owner == Owner::Root
                || matches!(block.owner, Owner::Row(r) if self.sel.is_selected(self.view[r as usize]));
            let near = if block.is_platform() {
                dist < sm::PLATFORM_LABEL_DISTANCE
            } else {
                dist < sm::FILE_LABEL_DISTANCE && files < sm::MAX_FILE_LABELS
            };
            if near || marked {
                files += usize::from(!block.is_platform());
                labels.push((b, dist));
            }
        }
        labels.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        for &(b, dist) in labels.iter() {
            let block = &self.scape.scene.blocks[b as usize];
            let Some(anchor) = pr.point(block.label_anchor()) else { continue };
            let marked = self.scape.hovered == Some(b)
                || matches!(block.owner, Owner::Row(r) if self.sel.is_selected(self.view[r as usize]));
            let text = if marked { c.accent } else { c.label_text };
            let (line, _) = pt.name_line(self.scape_name(block.owner), text, LABEL_MAX);
            let (w, h) = (f32::from(line.width()), pt.line_height(Size::Body));
            let rect = Rect::from_min_size(v2(anchor[0] - w / 2.0 - PAD, anchor[1] - h), v2(w + 2.0 * PAD, h));
            let alpha =
                if block.is_platform() { (1.0 - dist / sm::PLATFORM_LABEL_DISTANCE).clamp(0.4, 1.0) } else { 1.0 };
            pt.rect(rect, 3.0, faded(c.label_bg, alpha));
            pt.line(&line, rect.left() + PAD, rect.center().y, Size::Body);
        }
    }

    /// The panel about the hovered item (else the focused one) at the bottom left, and the controls at the bottom
    /// right.
    fn paint_info(&self, pt: &mut Painter, area: Rect, c: &ScapeColors) {
        let panel_right = self.paint_item_panel(pt, area, c).unwrap_or(area.left() + 300.0);
        let line = pt.shape(t("scape.hint"), Size::Small, c.label_text);
        let (w, h) = (f32::from(line.width()), pt.line_height(Size::Small));
        let r = Rect::from_min_size(
            v2(area.right() - w - 3.0 * PAD - 8.0, area.bottom() - h - 2.0 * PAD - 8.0),
            v2(w + 2.0 * PAD, h + 2.0 * PAD),
        );
        if r.left() > panel_right + 8.0 {
            pt.rect(r, 4.0, c.label_bg);
            pt.line(&line, r.left() + PAD, r.center().y, Size::Small);
        }
    }

    /// The panel about the hovered item (else the focused one); returns its right edge.
    fn paint_item_panel(&self, pt: &mut Painter, area: Rect, c: &ScapeColors) -> Option<f32> {
        let b = self.scape.hovered.or_else(|| self.sel.cursor.and_then(|i| self.scape_block_of_item(i)))?;
        let mut lines: [String; 3] = Default::default();
        self.describe(b, &mut lines);
        let (title, _) = pt.name_line(self.scape_name(self.scape.scene.blocks[b as usize].owner), c.label_text, 420.0);
        let rows = lines.each_ref().map(|l| (!l.is_empty()).then(|| pt.shape(l, Size::Small, c.label_text)));
        let shown = rows.iter().flatten();
        let width = shown.clone().map(|l| f32::from(l.width())).fold(f32::from(title.width()), f32::max);
        let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
        let height = body + small * shown.count() as f32 + 2.0 * PAD;
        let panel =
            Rect::from_min_size(v2(area.left() + 8.0, area.bottom() - height - 8.0), v2(width + 4.0 * PAD, height));
        pt.rect(panel, 4.0, c.label_bg);
        let x = panel.left() + 2.0 * PAD;
        let mut y = panel.top() + PAD + body / 2.0;
        pt.line(&title, x, y, Size::Body);
        y += body / 2.0 + small / 2.0;
        for row in rows.iter().flatten() {
            pt.line(row, x, y, Size::Small);
            y += small;
        }
        Some(panel.right())
    }

    /// What the information panel says about block `b`: kind and size, what is not shown, where it is.
    fn describe(&self, b: u32, out: &mut [String; 3]) {
        let block = &self.scape.scene.blocks[b as usize];
        let more = self.scape.scene.group_of(b).filter(|g| g.first == b).map_or(0, |g| g.more);
        match block.owner {
            Owner::Root => out[0] = filemar_core::tn!("common.items", self.view.len(), self.view.len()),
            Owner::Row(row) => {
                let it = self.listing.item(self.view[row as usize] as usize);
                if it.is_dir() {
                    out[0] = t("list.folder").to_owned();
                } else {
                    format::size_human(it.size, &mut out[0]);
                }
            }
            Owner::Node(n) => {
                let Some(tree) = &self.scape.tree else { return };
                let node = &tree.nodes[n as usize];
                match block.look {
                    Look::File(_) => format::size_human(node.size, &mut out[0]),
                    Look::Platform { read: true } => {
                        out[0] = filemar_core::tn!("common.items", node.entries as usize, node.entries)
                    }
                    Look::Platform { read: false } => out[0] = t("scape.not_read").to_owned(),
                }
                let path = tree.path(&self.folder, n);
                out[2] = path.to_string_lossy().into_owned();
            }
        }
        if more > 0 {
            out[1] = filemar_core::tn!("scape.more_not_shown", more as usize, more);
        }
    }
}

fn pp(p: P2) -> gpui::Point<Pixels> {
    point(px(p[0]), px(p[1]))
}

/// The screen rectangle around `pts`.
fn bounding(pts: &[P2]) -> Rect {
    let (mut lo, mut hi) = (v2(f32::MAX, f32::MAX), v2(f32::MIN, f32::MIN));
    for p in pts {
        (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(p[0]), lo.y.min(p[1]), hi.x.max(p[0]), hi.y.max(p[1]));
    }
    Rect::from_min_max(lo, hi)
}

/// A convex polygon as one path (a triangle fan).
fn fill(window: &mut Window, pts: &[P2], color: Rgba) {
    let mut path = Path::new(pp(pts[0]));
    for &p in &pts[1..] {
        path.line_to(pp(p));
    }
    window.paint_path(path, color);
}

fn outline(window: &mut Window, pts: &[P2], width: f32, color: Rgba) {
    let mut path = None;
    for i in 0..pts.len() {
        line_quad(&mut path, pts[i], pts[(i + 1) % pts.len()], width);
    }
    paint(window, path, color);
}

/// Adds the line `a`–`b` of `width` pixels to `path` as two triangles (no stroke tessellation).
fn line_quad(path: &mut Option<Path<Pixels>>, a: P2, b: P2, width: f32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 {
        return;
    }
    let (nx, ny) = (-dy / len * width * 0.5, dx / len * width * 0.5);
    let c = [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]].map(pp);
    let path = path.get_or_insert_with(|| Path::new(c[0]));
    let solid = (point(0.0, 1.0), point(0.0, 1.0), point(0.0, 1.0));
    path.push_triangle((c[0], c[1], c[2]), solid);
    path.push_triangle((c[0], c[2], c[3]), solid);
}

fn paint(window: &mut Window, path: Option<Path<Pixels>>, color: Rgba) {
    if let Some(path) = path {
        window.paint_path(path, color);
    }
}

/// The ground, with the sky above the horizon and a haze where they meet.
fn sky_and_ground(pt: &mut Painter, pr: &Projector, camera: &Camera, area: Rect, c: &ScapeColors) {
    pt.rect(area, 0.0, c.ground);
    let far = camera.pos + camera.flat_forward() * 10_000.0;
    let Some(h) = pr.point(far) else { return };
    let y = h[1].clamp(area.top(), area.bottom());
    let haze = Rect::from_min_max(v2(area.left(), y), v2(area.right(), (y + area.height() * 0.35).min(area.bottom())));
    if haze.height() > 0.5 {
        let g = linear_gradient(180.0, linear_color_stop(c.horizon, 0.0), linear_color_stop(c.ground, 1.0));
        pt.window.paint_quad(gpui::fill(haze.bounds(), g));
    }
    if y > area.top() + 0.5 {
        let sky = Rect::from_min_max(area.min, v2(area.right(), y));
        let g = linear_gradient(180.0, linear_color_stop(c.sky_top, 0.0), linear_color_stop(c.horizon, 1.0));
        pt.window.paint_quad(gpui::fill(sky.bounds(), g));
    }
}

/// Grid lines on the ground around the camera (one path).
fn grid(window: &mut Window, pr: &Projector, camera: &Camera, c: &ScapeColors) {
    let snap = |v: f32| (v / sm::GRID_SPACING).round() * sm::GRID_SPACING;
    let (cx, cz, r) = (snap(camera.pos.x), snap(camera.pos.z), sm::GRID_RADIUS);
    let steps = (r / sm::GRID_SPACING) as i32;
    let mut path = None;
    for i in -steps..=steps {
        let o = i as f32 * sm::GRID_SPACING;
        let lines: [(Vec3, Vec3); 2] = [
            (vec3(cx + o, 0.0, cz - r), vec3(cx + o, 0.0, cz + r)),
            (vec3(cx - r, 0.0, cz + o), vec3(cx + r, 0.0, cz + o)),
        ];
        for (a, b) in lines {
            if let Some((sa, sb)) = pr.segment(a, b) {
                line_quad(&mut path, sa, sb, 1.0);
            }
        }
    }
    paint(window, path, c.grid);
}
