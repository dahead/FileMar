//! One frame of the landscape: sky (lit by the clock, with stars) and ground, then in GPUI layers the ground grid,
//! links and lit trail ([`super::ground`]) and the platforms with the contact shadows of their near blocks, then
//! the files back to front – near ones as one path of triangles per side (no tessellation), small far ones as two
//! rectangles, each aged by its patina, the hinterland faded, the watcher's sinking and gliding blocks among them –
//! then the FSN view's light cones and the search beams (its search fading what does not lead to a match), and last the labels, the chosen road's names and the
//! information panel, and the FSN view's overview map over everything.

use super::super::FileList;
use super::super::format;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size, faded};
use super::ground::{self, line_quad};
use super::live::LIVE_BASE;
use super::looks::{self, Body, State};
use crate::theme::mix;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::i18n::t;
use filemar_core::scape::math::vec3;
use filemar_core::scape::project::{P2, Poly, Projector, Side, faces};
use filemar_core::scape::scene::{Look, Owner};
use filemar_core::scape::view;
use gpui::{Bounds, Context, Hitbox, Path, Pixels, Rgba, Window, point, px};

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
        (self.views.scape.area, self.core.body, self.core.origin) = (area, area, area.min);
        self.scape_sync(cx);
        let moving = self.scape_tick(window.modifiers().shift);
        let now = crate::anim::now();
        self.views.scape.live.on = !crate::anim::transitions_off(&crate::shared::Shared::get(cx).settings);
        let changing = self.views.scape.live.moving(now);
        self.scape_layout_map(area, cx);
        let over = hitbox.is_hovered(window) && !self.scape_in_map(self.core.pointer.pos);
        if !over {
            (self.views.scape.hovered, self.views.scape.roads.hovered, self.views.scape.roads.way) = (None, None, None);
        } else if moving {
            // The landscape moves under a resting pointer.
            self.views.scape.hovered = self.scape_pick(self.core.pointer.pos);
            let (road, way) = self.scape_hover_lines(self.core.pointer.pos, self.views.scape.hovered.is_none());
            (self.views.scape.roads.hovered, self.views.scape.roads.way) = (road, way);
        }
        let colors = ScapeColors::new(self.core.palette, self.views.scape.daylight());
        let pr = self.views.scape.projector();
        let budget = if crate::anim::software_rendering() { sm::BLOCK_BUDGET_SOFTWARE } else { sm::BLOCK_BUDGET };
        let mut visible = std::mem::take(&mut self.views.scape.visible);
        let mut labels = std::mem::take(&mut self.views.scape.labels);
        view::visible(&self.views.scape.scene, &pr, sm::DRAW_DISTANCE, budget, &mut visible);
        let camera = self.views.scape.camera;
        let mut painter = Painter::new(window, cx);
        painter.clipped(area, |pt| {
            ground::sky_and_ground(pt, &pr, &camera, area, &colors);
            // Geometry in layers: inside one, GPUI keeps the painting order without working out overlaps one by one
            // (most of a primitive's cost), but paints all its rectangles before its paths. So the ground's lines and
            // the platforms come first, then the files: small (far) ones as rectangles under the near ones' paths.
            let platforms = visible.partition_point(|v| self.views.scape.scene.blocks[v.0 as usize].is_platform());
            if changing {
                self.scape_live_entries(&mut visible, platforms, camera.pos, now);
            }
            pt.window.paint_layer(area.bounds(), |window| {
                ground::grid(window, &pr, &camera, &colors);
                let (roads, scene) = (&self.views.scape.roads, &self.views.scape.scene);
                let (trail, found) = (&self.views.scape.trail.lines, &self.views.scape.beams.wires);
                let way = roads.way.map_or(&[][..], |(r, m)| scene.way(&scene.road_members(r)[m]));
                ground::links(window, &pr, scene, (roads.hovered, roads.chosen), (trail, found, way), &colors);
                self.paint_blocks(window, &pr, &visible[..platforms], &colors);
            });
            pt.window.paint_layer(area.bounds(), |window| {
                self.paint_blocks(window, &pr, &visible[platforms..], &colors);
            });
            pt.window.paint_layer(area.bounds(), |window| {
                self.paint_cones(window, &pr, &visible, &colors);
                self.paint_beams(window, &pr, &colors);
            });
            self.paint_labels(pt, &pr, &visible, &mut labels, &colors);
            self.paint_road_labels(pt, &pr, &mut labels, &colors);
            self.paint_map(pt, &colors);
            self.paint_info(pt, area, &colors);
        });
        (self.views.scape.visible, self.views.scape.labels) = (visible, labels);
        if moving || changing {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    fn paint_blocks(&self, window: &mut Window, pr: &Projector, visible: &[(u32, f32)], c: &ScapeColors) {
        let eye = pr.eye();
        let mut poly = Poly::default();
        let focus = if self.core.keyboard_focus { self.core.sel.cursor } else { None };
        let now = crate::anim::now();
        let fsn = self.is_fsn();
        for &(b, dist) in visible {
            if b >= LIVE_BASE {
                self.paint_live_block(window, pr, b - LIVE_BASE, dist, c, now, &mut poly);
                continue;
            }
            let block = &self.views.scape.scene.blocks[b as usize];
            let state = if fsn { self.fsn_state(block, c) } else { State::PLAIN };
            let (selected, focused, faded_out) = match block.owner {
                Owner::Row(row) => {
                    let item = self.core.view[row as usize];
                    let it = self.core.listing.item(item as usize);
                    (self.core.sel.is_selected(item), focus == Some(item), self.fade(item, it) < 1.0)
                }
                Owner::Node(n) => (self.views.scape.picked.contains(&n), false, false),
                Owner::Root | Owner::Behind(_) => (false, false, false),
            };
            let mut base = state.material.unwrap_or_else(|| self.scape_color(block.look, block.patina, c));
            let mut sides = state.sides;
            // Every change of the color below applies to a pedestal's colored sides alike.
            let mut tint = |to: Rgba, amount: f32, base: &mut Rgba| {
                *base = mix(*base, to, amount);
                if let Some(s) = &mut sides {
                    *s = mix(*s, to, amount);
                }
            };
            if matches!(block.owner, Owner::Behind(_)) {
                tint(c.horizon, sm::HINTERLAND_FADE, &mut base);
            }
            // The platform a drag hovers over rises towards the pointer; a new block grows out of its platform.
            let mut aabb = block.aabb;
            let grown = self.views.scape.live.grown(b, now);
            if grown < 1.0 {
                aabb.max.y = aabb.min.y + (aabb.max.y - aabb.min.y) * grown.max(0.02);
            }
            if self.views.scape.drop_block == Some(b) {
                aabb.max.y += sm::DROP_RISE;
                tint(c.accent, 0.5, &mut base);
            }
            // In the FSN view a light cone marks the selection: the box is only lit by it.
            if selected {
                if fsn { tint(WHITE, sm::CONE_LIT, &mut base) } else { tint(c.accent, 0.6, &mut base) }
            }
            if self.views.scape.hovered == Some(b) {
                tint(WHITE, 0.2, &mut base);
            }
            // The FSN view shows hidden and cut items by their bodies instead.
            if faded_out && state.body == Body::Solid {
                tint(c.horizon, 0.45, &mut base);
            }
            if self.scape_search_faded(b) {
                tint(c.horizon, sm::SEARCH_FADE, &mut base);
            }
            // A small block is two rectangles (its body and its top) instead of three sides: at a few pixels the
            // shapes look the same, and rectangles cost GPUI a fraction of a path.
            let marked = selected || focused || self.views.scape.hovered == Some(b);
            if !marked
                && !block.is_platform()
                && pr.pixels(aabb.radius() * 2.0, dist) < sm::DETAIL_PIXELS
                && pr.outline(&aabb, &mut poly)
            {
                let side = sm::fog(sm::shade(base, sm::side_light(Side::Front)), c.horizon, dist);
                let body = bounding(poly.points());
                let (lo, hi) = (aabb.min, aabb.max);
                let top =
                    [vec3(lo.x, hi.y, lo.z), vec3(hi.x, hi.y, lo.z), vec3(hi.x, hi.y, hi.z), vec3(lo.x, hi.y, hi.z)];
                // The top is the body's upper border: one primitive per block instead of two (the overview of a
                // large folder is thousands of them, and GPUI's cost is per primitive).
                let top_h = if eye.y > hi.y && pr.polygon(&top, &mut poly) {
                    (bounding(poly.points()).bottom() - body.top()).clamp(0.0, body.height())
                } else {
                    0.0
                };
                looks::small(window, body.bounds(), top_h, side, sm::fog(base, c.horizon, dist), state.body);
                continue;
            }
            if fsn {
                self.paint_rings(window, pr, &aabb, block.is_platform(), state.tags, dist, c, &mut poly);
            }
            if state.body == Body::Wire {
                looks::wire(window, pr, &aabb, sm::fog(base, c.horizon, dist));
            } else {
                faces(&aabb, eye, |quad, side| {
                    if !pr.polygon(&quad, &mut poly) {
                        return;
                    }
                    let color = match sides {
                        Some(s) if side != Side::Top => s,
                        _ => base,
                    };
                    let color = sm::fog(sm::shade(color, sm::side_light(side)), c.horizon, dist);
                    looks::face(window, poly.points(), color, state.body);
                    if (selected || focused) && !fsn {
                        outline(window, poly.points(), if focused { 2.0 } else { 1.0 }, c.accent);
                    }
                });
            }
            if state.denied {
                looks::rim(window, pr, &aabb, dist, c, &mut poly);
            }
            if block.is_platform() {
                if state.body == Body::Solid {
                    self.paint_shadows(window, pr, b, aabb.max.y, c);
                }
                if fsn {
                    self.paint_ragged(window, pr, b, &aabb, dist, c, &mut poly);
                }
            }
        }
    }

    /// A sinking or gliding block (live entry `k`), fogged like the others; a sinking one fades as it goes.
    #[allow(clippy::too_many_arguments)]
    fn paint_live_block(
        &self,
        window: &mut Window,
        pr: &Projector,
        k: u32,
        dist: f32,
        c: &ScapeColors,
        now: f64,
        poly: &mut Poly,
    ) {
        let Some((aabb, look, patina, fade)) = self.scape_live_block(k, now) else { return };
        let base = mix(self.scape_color(look, patina, c), c.horizon, fade * 0.8);
        faces(&aabb, pr.eye(), |quad, side| {
            if pr.polygon(&quad, poly) {
                fill(window, poly.points(), sm::fog(sm::shade(base, sm::side_light(side)), c.horizon, dist));
            }
        });
    }

    /// The color of a block of `look` aged `patina`: in the FSN view a file's color is its age, as in the original;
    /// everything else takes on its patina.
    fn scape_color(&self, look: Look, patina: f32, c: &ScapeColors) -> Rgba {
        let base = match look {
            Look::File(_) if self.is_fsn() => return c.age(patina),
            Look::Platform { read: true } => c.platform,
            Look::Platform { read: false } => c.platform_unread,
            Look::File(class) => c.file(class),
        };
        sm::patina(base, patina, c.dust)
    }

    /// Labels of the nearest platforms and files (and always of the hovered, selected and focused items and of the
    /// folder the chosen road starts at), far ones first so near ones stay readable. The chosen road's subfolders
    /// have their names on the road instead.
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
            if b >= LIVE_BASE {
                continue;
            }
            let block = &self.views.scape.scene.blocks[b as usize];
            if block.is_platform() && self.scape_on_road(b) {
                continue;
            }
            let marked = self.views.scape.hovered == Some(b)
                || matches!(block.owner, Owner::Root | Owner::Behind(0))
                || self.scape_road_parent(b)
                || self.scape_is_selected(block.owner);
            let near = if block.is_platform() {
                dist < sm::PLATFORM_LABEL_DISTANCE
            } else {
                dist < sm::FILE_LABEL_DISTANCE && files < sm::MAX_FILE_LABELS
            };
            // The FSN view's search leaves the faded objects unnamed.
            if (near && !self.scape_search_faded(b)) || marked {
                files += usize::from(!block.is_platform());
                labels.push((b, dist));
            }
        }
        labels.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        for &(b, dist) in labels.iter() {
            let block = &self.views.scape.scene.blocks[b as usize];
            let Some(anchor) = pr.point(block.label_anchor()) else { continue };
            let marked = self.views.scape.hovered == Some(b) || self.scape_is_selected(block.owner);
            let text = if marked { c.accent } else { c.label_text };
            let alpha =
                if block.is_platform() { (1.0 - dist / sm::PLATFORM_LABEL_DISTANCE).clamp(0.4, 1.0) } else { 1.0 };
            // The anchor is the label's bottom middle.
            let center = v2(anchor[0], anchor[1] - pt.line_height(Size::Body) / 2.0);
            label(pt, self.scape_name(block.owner), center, text, faded(c.label_bg, alpha), None);
        }
    }

    /// The panel about the hovered item (else the focused one) at the bottom left, and the controls at the bottom
    /// right. The FSN view shows everything about its items by their shapes and colors and has no panel.
    fn paint_info(&self, pt: &mut Painter, area: Rect, c: &ScapeColors) {
        let panel = if self.is_fsn() { None } else { self.paint_item_panel(pt, area, c) };
        let panel_right = panel.unwrap_or(area.left() + 300.0);
        let hint = if self.is_fsn() { t("scape.fsn_hint") } else { t("scape.hint") };
        let line = pt.shape(hint, Size::Small, c.label_text);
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
        let b = self.views.scape.hovered.or_else(|| self.core.sel.cursor.and_then(|i| self.scape_block_of_item(i)))?;
        let mut lines: [String; 4] = Default::default();
        self.describe(b, &mut lines);
        let (title, _) =
            pt.name_line(self.scape_name(self.views.scape.scene.blocks[b as usize].owner), c.label_text, 420.0);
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

    /// Whether the item `owner` stands for is selected (or, found in the subfolders, picked).
    pub(super) fn scape_is_selected(&self, owner: Owner) -> bool {
        match owner {
            Owner::Row(r) => self.core.sel.is_selected(self.core.view[r as usize]),
            Owner::Node(n) => self.views.scape.picked.contains(&n),
            Owner::Root | Owner::Behind(_) => false,
        }
    }

    /// What the information panel says about block `b`: kind and size, a folder's total size, what is not shown,
    /// where it is.
    fn describe(&self, b: u32, out: &mut [String; 4]) {
        let block = &self.views.scape.scene.blocks[b as usize];
        let platform = self.views.scape.scene.group_of(b).filter(|g| g.first == b);
        let more = platform.map_or(0, |g| g.more);
        if let Some(g) = platform
            && let Some(size) = g.size
        {
            let mut text = String::new();
            format::size_human(size, &mut text);
            out[1] = if g.exact {
                filemar_core::tf!("scape.size_in_all", text)
            } else {
                filemar_core::tf!("scape.size_at_least", text)
            };
        }
        match block.owner {
            Owner::Root => out[0] = filemar_core::tn!("common.items", self.core.view.len(), self.core.view.len()),
            Owner::Row(row) => {
                let it = self.core.listing.item(self.core.view[row as usize] as usize);
                if it.is_dir() {
                    out[0] = t("list.core.folder").to_owned();
                } else {
                    format::size_human(it.size, &mut out[0]);
                }
            }
            Owner::Node(n) => {
                let Some(tree) = &self.views.scape.tree else { return };
                let node = &tree.nodes[n as usize];
                match block.look {
                    Look::File(_) => format::size_human(node.size, &mut out[0]),
                    Look::Platform { read: true } => {
                        out[0] = filemar_core::tn!("common.items", node.entries as usize, node.entries)
                    }
                    Look::Platform { read: false } => out[0] = t("scape.not_read").to_owned(),
                }
                let path = tree.path(&self.core.folder, n);
                out[3] = path.to_string_lossy().into_owned();
            }
            Owner::Behind(i) => self.scape_describe_behind(i, out),
        }
        if more > 0 {
            out[2] = filemar_core::tn!("scape.more_not_shown", more as usize, more);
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
pub(super) fn fill(window: &mut Window, pts: &[P2], color: Rgba) {
    let mut path = Path::new(pp(pts[0]));
    for &p in &pts[1..] {
        path.line_to(pp(p));
    }
    window.paint_path(path, color);
}

pub(super) fn outline(window: &mut Window, pts: &[P2], width: f32, color: Rgba) {
    let mut path = None;
    for i in 0..pts.len() {
        line_quad(&mut path, pts[i], pts[(i + 1) % pts.len()], width);
    }
    ground::paint(window, path, color);
}

/// A name on a rounded plate centered at `center` (with a border of `border`), shortened in the middle when it is
/// too wide.
pub(super) fn label(pt: &mut Painter, name: &str, center: V2, text: Rgba, bg: Rgba, border: Option<Rgba>) {
    let (line, _) = pt.name_line(name, text, LABEL_MAX);
    let (w, h) = (f32::from(line.width()), pt.line_height(Size::Body));
    let rect = Rect::from_center_size(center, v2(w + 2.0 * PAD, h));
    pt.rect(rect, 3.0, bg);
    if let Some(border) = border {
        pt.stroke(rect, 3.0, 1.0, border);
    }
    pt.line(&line, rect.left() + PAD, rect.center().y, Size::Body);
}
