//! The world map and the overview. The world map shows the folder tree as levels on paths: the folders above the
//! shown one, the ones walked through and the shown one's subfolders, deeper ones lower down (the underground
//! darker), walked-through levels filled in their theme's color, the shown one ringed in the accent color; a click
//! travels there. The overview shows the whole part at a glance: every item as a mark in its kind's color and shape
//! (colorblind-safe colors, and the shape tells the kind too), houses as tall blocks, tagged ones ringed, the signposts'
//! groups in between, the character's place marked; a click warps there.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::Overlay;
use super::Plat;
use super::hud::chain;
use super::render::Pic;
use crate::list::view_cx::{ListRequest, ViewMut, ViewRead};
use crate::theme::plat as tp;
use filemar_fs::listing::ItemIx;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use gpui::Rgba;
use std::collections::HashMap;
use std::path::PathBuf;

const PATH: Rgba = Rgba { r: 0.85, g: 0.72, b: 0.45, a: 0.8 };
const UNVISITED: Rgba = Rgba { r: 0.55, g: 0.57, b: 0.6, a: 1.0 };
const UNDERGROUND: Rgba = Rgba { r: 0.1, g: 0.08, b: 0.06, a: 0.55 };

/// A kind's color (Okabe–Ito, readable with color blindness) by the file classes' art index, and its shape:
/// 0 square, 1 circle, 2 diamond.
fn kind_look(art: u8) -> (Rgba, u8) {
    let c = |rgb: u32| gpui::rgb(rgb);
    match art {
        0 => (c(0x56B4E9), 0),
        1 => (c(0x0072B2), 0),
        2 => (c(0x009E73), 1),
        3 => (c(0xCC79A7), 1),
        4 => (c(0xD55E00), 1),
        5 => (c(0xE69F00), 2),
        6 => (c(0xF0E442), 2),
        _ => (c(0x999999), 0),
    }
}

/// A folder on the world map.
struct Place {
    path: PathBuf,
    parent: Option<usize>,
    children: Vec<usize>,
    depth: usize,
    x: f32,
}

impl Plat {
    /// The folders the map shows, as a forest in display order.
    fn places(&self, vcx: &ViewRead<'_>) -> Vec<Place> {
        let mut places: Vec<Place> = Vec::new();
        let mut index: HashMap<PathBuf, usize> = HashMap::new();
        let mut add = |path: &std::path::Path, places: &mut Vec<Place>| {
            let mut parent = None;
            for (depth, p) in chain(path).into_iter().enumerate() {
                let k = match index.get(&p) {
                    Some(&k) => k,
                    None => {
                        let k = places.len();
                        places.push(Place { path: p.clone(), parent, children: Vec::new(), depth, x: 0.0 });
                        if let Some(up) = parent {
                            places[up].children.push(k);
                        }
                        index.insert(p, k);
                        k
                    }
                };
                parent = Some(k);
            }
        };
        add(vcx.core.folder(), &mut places);
        for p in &self.screen.visited {
            add(p, &mut places);
        }
        let dirs =
            vcx.core.shown().view().iter().filter(|&&i| vcx.core.listing().item(i).is_dir()).take(tp::MAP_CHILDREN);
        for &i in dirs {
            add(&vcx.item_path(i), &mut places);
        }
        // Leaves get the next slot from the left, a folder the middle of its children.
        let mut next = 0.0;
        let roots: Vec<usize> = (0..places.len()).filter(|&k| places[k].parent.is_none()).collect();
        fn lay(k: usize, places: &mut [Place], next: &mut f32) {
            let kids = places[k].children.clone();
            if kids.is_empty() {
                places[k].x = *next;
                *next += 1.0;
                return;
            }
            for &c in &kids {
                lay(c, places, next);
            }
            places[k].x = (places[kids[0]].x + places[kids[kids.len() - 1]].x) / 2.0;
        }
        for r in roots {
            lay(r, &mut places, &mut next);
        }
        places
    }

    pub(super) fn paint_map(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter) {
        let a = self.paint.area;
        pt.rect(a, 0.0, Rgba { a: 0.92, ..tp::PLATE_SOLID });
        let places = self.places(&vcx.read());
        let (_, text, dim) = self.label_colors(pt.cx);
        pt.text(
            v2(a.left() + tp::MAP_MARGIN, a.top() + tp::MAP_MARGIN),
            Align::Left,
            t("plat.world_map"),
            Size::MapTitle,
            text,
        );
        let inner = a.shrink2(v2(tp::MAP_MARGIN, tp::MAP_MARGIN));
        let inner = Rect::from_min_max(v2(inner.left(), inner.top() + 2.0 * tp::MAP_MARGIN), inner.max);
        let leaves = places.iter().map(|p| p.x).fold(0.0f32, f32::max) + 1.0;
        let depths = places.iter().map(|p| p.depth).max().unwrap_or(0) + 1;
        let slot = inner.width() / leaves;
        let row = (inner.height() / depths as f32).min(tp::MAP_ROW);
        let at = |p: &Place| v2(inner.left() + (p.x + 0.5) * slot, inner.top() + (p.depth as f32 + 0.3) * row);
        if depths > tp::UNDERGROUND {
            let y = inner.top() + (tp::UNDERGROUND as f32) * row;
            pt.rect(Rect::from_min_max(v2(a.left(), y), a.max), 0.0, UNDERGROUND);
        }
        for p in &places {
            if let Some(up) = p.parent {
                let (from, to) = (at(&places[up]), at(p));
                pt.polyline(&[from, v2(from.x, (from.y + to.y) / 2.0), v2(to.x, (from.y + to.y) / 2.0), to], 3.0, PATH);
            }
        }
        let accent = vcx.core.palette().accent;
        let mut hits = Vec::new();
        for p in &places {
            let c = at(p);
            let current = p.path == vcx.core.folder();
            let visited = self.screen.visited.contains(&p.path);
            if visited {
                let fill = super::art::THEMES[self.theme_of(&p.path, pt.cx)].top;
                pt.circle_filled(c, tp::MAP_NODE, gpui::rgb(fill & 0xFF_FFFF));
            } else {
                pt.circle_filled(c, tp::MAP_NODE, tp::PLATE_SOLID);
                pt.circle_stroke(c, tp::MAP_NODE, 2.0, UNVISITED);
            }
            if current {
                pt.circle_stroke(c, tp::MAP_NODE + 4.0, 3.0, accent);
            }
            let room = if current || slot >= 48.0 { slot.max(120.0) } else { 0.0 };
            if room > 0.0 {
                let name = self.folder_name(&p.path);
                let (line, _) = pt.name_line_in(&name, Size::Small, if visited { text } else { dim }, room - 6.0);
                pt.line(&line, c.x - f32::from(line.width()) / 2.0, c.y + tp::MAP_NODE + 10.0, Size::Small);
            }
            let r = Rect::from_center_size(c, v2(slot.clamp(2.0 * tp::MAP_NODE, 48.0), row.min(32.0)));
            hits.push((r, p.path.clone()));
        }
        self.screen.hits.places = hits;
    }

    /// A click on the world map: a folder travels there; anywhere else closes the map.
    pub(super) fn map_click(&mut self, vcx: &mut ViewMut<'_>, p: V2, cx: &mut gpui::Context<FileList>) {
        self.screen.overlay = Overlay::None;
        if let Some((_, path)) = self.screen.hits.places.iter().find(|(r, _)| r.contains(p)).cloned()
            && path != vcx.core.folder()
        {
            vcx.request(ListRequest::Navigate { path, reselect: None });
        }
        cx.notify();
    }

    pub(super) fn paint_overview(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter) {
        let a = self.paint.area;
        let l = &self.course.level;
        let mut marks: Vec<(usize, ItemIx, bool)> = l.objects.iter().map(|o| (o.pos, o.item, o.hidden)).collect();
        marks.extend(l.houses.iter().map(|h| (h.pos, h.item, h.hidden)));
        marks.sort_unstable_by_key(|m| m.0);
        let n = marks.len();
        let title = if self.parts(&vcx.read()) > 1 {
            tf!("plat.overview_part", self.course.part + 1, self.parts(&vcx.read()), tn!("common.items", n, n))
        } else {
            tf!("plat.overview", tn!("common.items", n, n))
        };
        let width = (a.width() - 32.0).max(200.0);
        let r = self.panel_frame(pt, tp::LIST_ROWS + 2, &title, width);
        let (_, text, _) = self.label_colors(pt.cx);
        let cell = tp::OVERVIEW_CELL;
        let (left, right) = (r.left() + 12.0, r.right() - 12.0);
        let (mut x, mut y) = (left, r.top() + tp::LIST_ROW * 1.8);
        let line = cell + 10.0;
        let accent = vcx.core.palette().accent;
        let mut rows = Vec::new();
        let posts = self.course.level.posts.clone();
        let mut posts = posts.iter().peekable();
        let focus = self.focus_item(&vcx.read());
        for &(pos, item, hidden) in &marks {
            while let Some(p) = posts.next_if(|p| p.pos <= pos) {
                let label = self.sign_text(&vcx.read(), p.sign);
                let w = f32::from(pt.shape(&label, Size::Small, text).width());
                if x + w + cell > right {
                    (x, y) = (left, y + line);
                }
                if x > left {
                    x += 6.0;
                }
                pt.text(v2(x, y), Align::Left, &label, Size::Small, gpui::rgb(0xF2C230));
                x += w + 4.0;
            }
            if x + cell > right {
                (x, y) = (left, y + line);
            }
            if y > r.bottom() - cell {
                break;
            }
            let c = v2(x + cell / 2.0, y);
            if vcx.core.sel().is_selected(item) || focus == Some(item) {
                pt.circle_stroke(c, cell * 0.62, 2.0, accent);
            }
            let alpha = if hidden { 0.5 } else { 1.0 };
            match self.pic(&vcx.read(), item) {
                Pic::File(art) => mark(pt, c, cell * 0.36, kind_look(art), alpha),
                Pic::Critter(color) => {
                    pt.circle_filled(c, cell * 0.3, Rgba { a: alpha, ..gpui::rgb(color & 0xFF_FFFF) })
                }
                _ => {
                    let house = Rect::from_center_size(c, v2(cell * 0.7, cell * 0.95));
                    pt.rect(house, 1.0, Rgba { a: alpha, ..gpui::rgb(0xC8B89A) });
                }
            }
            rows.push((Rect::from_center_size(c, v2(cell, cell)), item.as_usize()));
            x += cell + tp::OVERVIEW_GAP;
        }
        self.screen.hits.rows = rows;
    }

    /// A click on the overview: an item warps the character there; anywhere else closes it.
    pub(super) fn overview_click(&mut self, vcx: &mut ViewMut<'_>, p: V2, cx: &mut gpui::Context<FileList>) {
        // The rows hold the items of the last paint's level: none while the list changed since.
        let current = self.level_items(&vcx.read()).is_some();
        let hit = self
            .screen
            .hits
            .rows
            .iter()
            .find(|(r, _)| current && r.contains(p))
            .map(|&(_, item)| ItemIx::from_usize(item));
        if let Some(item) = hit {
            self.warp_to(vcx, item, cx);
            self.screen.moved_once = true;
        }
        if hit.is_some() || !self.screen.hits.panel.contains(p) {
            self.screen.overlay = Overlay::None;
        }
        cx.notify();
    }
}

/// A kind's mark: its shape in its color.
fn mark(pt: &mut Painter, c: V2, r: f32, (color, shape): (Rgba, u8), alpha: f32) {
    let color = Rgba { a: alpha, ..color };
    match shape {
        1 => pt.circle_filled(c, r, color),
        2 => pt.polygon(
            &[c + v2(0.0, -r * 1.2), c + v2(r * 1.2, 0.0), c + v2(0.0, r * 1.2), c + v2(-r * 1.2, 0.0)],
            color,
        ),
        _ => pt.rect(Rect::from_center_size(c, v2(2.0 * r, 2.0 * r)), 2.0, color),
    }
}
