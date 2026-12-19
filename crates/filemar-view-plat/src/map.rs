//! The world map and the overview. The world map shows the folder tree as levels on paths: the folders above the
//! shown one, the ones walked through and the shown one's subfolders, deeper ones lower down (the underground
//! darker), walked-through levels filled in the default theme's color of their path, the shown one ringed in the
//! accent color; a click travels there. The arrow keys choose a folder (the shown one at first; ← → its neighbors on
//! the same depth, ↑ the parent, ↓ the nearest subfolder), marked by an arrow above it, and Enter or the interact key
//! travels there. The overview shows the whole part at a glance: every item as a mark in its
//! kind's color and shape (colorblind-safe colors, and the shape tells the kind too), houses as tall blocks, tagged
//! ones ringed, the zones' names in between, the character's place marked; a click warps there.

use super::act::Act;
use super::hud::OwnHit;
use super::hud::PlatHud;
use super::prefs::Prefs;
use super::{Overlay, Stage};
use crate::model::{Action, Exhibit, MarkShape, ZoneName};
use crate::theme as tp;
use filemar_core::keys::Key;
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::path::Place;
use filemar_fs::tree::FileClass;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::explore::breadcrumbs::Breadcrumbs;
use filemar_view::explore::panel::PanelHit;
use filemar_view::explore::plate::Plate;
use filemar_view::explore::visited::Visited;
use filemar_view::view_cx::ViewRead;
use filemar_view::view_parts;
use gpui::Rgba;
use std::collections::HashMap;

const PATH: Rgba = Rgba { r: 0.85, g: 0.72, b: 0.45, a: 0.8 };
const UNVISITED: Rgba = Rgba { r: 0.55, g: 0.57, b: 0.6, a: 1.0 };
const UNDERGROUND: Rgba = Rgba { r: 0.1, g: 0.08, b: 0.06, a: 0.55 };

/// The color of a file class's mark (Okabe–Ito, readable with color blindness).
fn mark_color(class: FileClass) -> Rgba {
    gpui::rgb(match class {
        FileClass::Document => 0x56B4E9,
        FileClass::Code => 0x0072B2,
        FileClass::Image => 0x009E73,
        FileClass::Audio => 0xCC79A7,
        FileClass::Video => 0xD55E00,
        FileClass::Archive => 0xE69F00,
        FileClass::Binary => 0xF0E442,
        FileClass::Other => 0x999999,
    })
}

/// An item of the overview: its row in the list's order.
struct Mark {
    pos: Row,
    item: ItemIx,
    hidden: bool,
}

/// A folder on the world map.
struct MapNode {
    place: Place,
    parent: Option<usize>,
    children: Vec<usize>,
    depth: usize,
    x: f32,
}

/// The folder chosen on the world map with the arrow keys: the shown one until a key moves on.
#[derive(Clone, Debug, Default)]
pub(crate) enum MapChoice {
    #[default]
    Shown,
    Folder(Place),
}

/// A step on the world map with an arrow key: to the neighbor left or right on the same depth, up to the parent,
/// down to the nearest subfolder.
#[derive(Clone, Copy)]
enum MapStep {
    Left,
    Right,
    Up,
    Down,
}

impl MapStep {
    fn of(key: Key) -> Option<MapStep> {
        match key {
            Key::ArrowLeft => Some(MapStep::Left),
            Key::ArrowRight => Some(MapStep::Right),
            Key::ArrowUp => Some(MapStep::Up),
            Key::ArrowDown => Some(MapStep::Down),
            _ => None,
        }
    }
}

/// The folders the world map shows, as a forest in display order: the shown folder's chain, the visited folders'
/// chains and the shown folder's first subfolders, each laid out at a slot (leaves from the left, a folder in the
/// middle of its children) and a depth.
struct WorldMap {
    nodes: Vec<MapNode>,
}

impl WorldMap {
    fn of(visited: &Visited, vcx: &ViewRead<'_>) -> WorldMap {
        let mut nodes: Vec<MapNode> = Vec::new();
        let mut index: HashMap<Place, usize> = HashMap::new();
        let mut add = |place: &Place, nodes: &mut Vec<MapNode>| {
            let mut parent = None;
            for (depth, p) in Breadcrumbs::chain(place).into_iter().enumerate() {
                let k = match index.get(&p) {
                    Some(&k) => k,
                    None => {
                        let k = nodes.len();
                        nodes.push(MapNode { place: p.clone(), parent, children: Vec::new(), depth, x: 0.0 });
                        if let Some(up) = parent {
                            nodes[up].children.push(k);
                        }
                        index.insert(p, k);
                        k
                    }
                };
                parent = Some(k);
            }
        };
        if let Some(place) = vcx.core.place() {
            add(place, &mut nodes);
        }
        for p in visited.iter() {
            add(p, &mut nodes);
        }
        let dirs =
            vcx.core.shown().view().iter().filter(|&&i| vcx.core.listing().item(i).is_dir()).take(tp::MAP_CHILDREN);
        for place in dirs.filter_map(|&i| vcx.item_place(i)) {
            add(&place, &mut nodes);
        }
        // Leaves get the next slot from the left, a folder the middle of its children.
        let mut next = 0.0;
        let roots: Vec<usize> = (0..nodes.len()).filter(|&k| nodes[k].parent.is_none()).collect();
        fn lay(k: usize, nodes: &mut [MapNode], next: &mut f32) {
            let kids = nodes[k].children.clone();
            if kids.is_empty() {
                nodes[k].x = *next;
                *next += 1.0;
                return;
            }
            for &c in &kids {
                lay(c, nodes, next);
            }
            nodes[k].x = (nodes[kids[0]].x + nodes[kids[kids.len() - 1]].x) / 2.0;
        }
        for r in roots {
            lay(r, &mut nodes, &mut next);
        }
        WorldMap { nodes }
    }

    /// The node `choice` means: its folder, else (gone from the map, or nothing chosen yet) the shown one at
    /// `shown`.
    fn chosen(&self, choice: &MapChoice, shown: Option<&Place>) -> Option<usize> {
        let find = |place: &Place| self.nodes.iter().position(|n| &n.place == place);
        let folder = match choice {
            MapChoice::Shown => None,
            MapChoice::Folder(place) => find(place),
        };
        folder.or_else(|| shown.and_then(find))
    }

    /// The node a step from node `k` reaches; `k` itself where there is none.
    fn step(&self, k: usize, step: MapStep) -> usize {
        let n = &self.nodes[k];
        let beside = |k2: &usize| self.nodes[*k2].depth == n.depth && *k2 != k;
        let x = |k2: &usize| self.nodes[*k2].x;
        let reached = match step {
            MapStep::Up => n.parent,
            MapStep::Down => {
                n.children.iter().copied().min_by(|a, b| (x(a) - n.x).abs().total_cmp(&(x(b) - n.x).abs()))
            }
            MapStep::Left => {
                (0..self.nodes.len()).filter(beside).filter(|k2| x(k2) < n.x).max_by(|a, b| x(a).total_cmp(&x(b)))
            }
            MapStep::Right => {
                (0..self.nodes.len()).filter(beside).filter(|k2| x(k2) > n.x).min_by(|a, b| x(a).total_cmp(&x(b)))
            }
        };
        reached.unwrap_or(k)
    }
}

impl PlatHud {
    /// The world map over `a`.
    pub(super) fn paint_map(&mut self, a: Rect, vcx: &ViewRead<'_>, pt: &mut Painter, prefs: &Prefs) {
        pt.rect(a, 0.0, Rgba { a: 0.92, ..tp::PLATE_SOLID });
        let map = WorldMap::of(&self.visited, vcx);
        let chosen = match &self.overlay {
            Overlay::Map(choice) => map.chosen(choice, vcx.core.place()),
            _ => None,
        };
        let places = map.nodes;
        let Plate { text, dim, .. } = prefs.plate;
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
        let at = |p: &MapNode| v2(inner.left() + (p.x + 0.5) * slot, inner.top() + (p.depth as f32 + 0.3) * row);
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
        for (k, p) in places.iter().enumerate() {
            let c = at(p);
            let current = Some(&p.place) == vcx.core.place();
            let is_chosen = chosen == Some(k);
            let visited = self.visited.contains(&p.place);
            if visited {
                let fill = super::art::Theme::of(super::kind::theme_of(&p.place.to_path())).top;
                pt.circle_filled(c, tp::MAP_NODE, gpui::rgb(fill & 0xFF_FFFF));
            } else {
                pt.circle_filled(c, tp::MAP_NODE, tp::PLATE_SOLID);
                pt.circle_stroke(c, tp::MAP_NODE, 2.0, UNVISITED);
            }
            if current {
                pt.circle_stroke(c, tp::MAP_NODE + 4.0, 3.0, accent);
            }
            if is_chosen {
                let tip = v2(c.x, c.y - tp::MAP_CHOSEN_ABOVE);
                let top = tip.y - tp::MAP_CHOSEN_H;
                pt.polygon(&[tip, v2(c.x - tp::MAP_CHOSEN_HALF, top), v2(c.x + tp::MAP_CHOSEN_HALF, top)], text);
            }
            let room = if current || is_chosen || slot >= 48.0 { slot.max(120.0) } else { 0.0 };
            if room > 0.0 {
                let name = view_parts::place_name(&p.place, vcx.host(), pt.cx);
                let (line, _) = pt.name_line_in(&name, Size::Small, if visited { text } else { dim }, room - 6.0);
                pt.line(&line, c.x - f32::from(line.width()) / 2.0, c.y + tp::MAP_NODE + 10.0, Size::Small);
            }
            let r = Rect::from_center_size(c, v2(slot.clamp(2.0 * tp::MAP_NODE, 48.0), row.min(32.0)));
            hits.push((r, p.place.clone()));
        }
        self.hits.places = hits;
        let keys = tf!("plat.map_keys", prefs.key_label(Action::Interact), prefs.key_label(Action::Map));
        pt.text(v2(a.center().x, a.bottom() - tp::MAP_MARGIN), Align::Center, &keys, Size::Small, dim);
    }

    /// A key on the world map (`action`: the one bound to it): an arrow key chooses a folder, Enter or the interact
    /// key travels to the chosen one, Esc or the map's own key closes the map.
    pub(super) fn map_key(&mut self, vcx: &ViewRead<'_>, key: Option<Key>, action: Option<Action>) -> Act {
        let Overlay::Map(choice) = &self.overlay else { return Act::None };
        if key == Some(Key::Escape) || action == Some(Action::Map) {
            self.overlay = Overlay::None;
            return Act::None;
        }
        let map = WorldMap::of(&self.visited, vcx);
        let Some(k) = map.chosen(choice, vcx.core.place()) else { return Act::None };
        if let Some(step) = key.and_then(MapStep::of) {
            self.overlay = Overlay::Map(MapChoice::Folder(map.nodes[map.step(k, step)].place.clone()));
            return Act::None;
        }
        if key != Some(Key::Enter) && action != Some(Action::Interact) {
            return Act::None;
        }
        self.overlay = Overlay::None;
        let place = &map.nodes[k].place;
        if Some(place) == vcx.core.place() { Act::None } else { Act::Navigate(place.clone()) }
    }

    /// A click on the world map: a folder travels there; anywhere else closes the map.
    pub(super) fn map_click(&mut self, vcx: &ViewRead<'_>, p: V2) -> Act {
        self.overlay = Overlay::None;
        match self.hits.places.iter().find(|(r, _)| r.contains(p)).cloned() {
            Some((_, place)) if Some(&place) != vcx.core.place() => Act::Navigate(place),
            _ => Act::None,
        }
    }

    /// The overview of `stage`'s part.
    pub(super) fn paint_overview(&mut self, stage: &Stage<'_>, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let prefs = stage.prefs;
        let a = stage.paint.area;
        let l = &stage.course.level;
        let files = l.objects.iter().map(|o| Mark { pos: o.pos, item: o.item, hidden: o.hidden });
        let mut marks: Vec<Mark> = files.collect();
        marks.extend(l.houses.iter().map(|h| Mark { pos: h.pos, item: h.item, hidden: h.hidden }));
        marks.sort_unstable_by_key(|m| m.pos);
        let n = marks.len();
        let parts = super::parts(vcx);
        let title = if parts > 1 {
            tf!("plat.overview_part", stage.course.part.number(), parts, tn!("common.items", n, n))
        } else {
            tf!("plat.overview", tn!("common.items", n, n))
        };
        let width = (a.width() - 32.0).max(200.0);
        let r = self.panel_frame(a, stage.prefs, pt, (tp::LIST_ROWS + 2, &title), width);
        let Plate { text, .. } = prefs.plate;
        let cell = tp::OVERVIEW_CELL;
        let (left, right) = (r.left() + 12.0, r.right() - 12.0);
        let (mut x, mut y) = (left, r.top() + tp::LIST_ROW * 1.8);
        let line = cell + 10.0;
        let accent = vcx.core.palette().accent;
        let mut rows = Vec::new();
        let mut zones = l.zones.iter().filter(|z| z.name != ZoneName::None).peekable();
        let focus = stage.course.focus_item(vcx);
        for &Mark { pos, item, hidden } in &marks {
            while let Some(z) = zones.next_if(|z| z.pos <= pos) {
                let label = stage.watch.zones.text(z.name);
                let w = f32::from(pt.shape(label, Size::Small, text).width());
                if x + w + cell > right {
                    (x, y) = (left, y + line);
                }
                if x > left {
                    x += 6.0;
                }
                pt.text(v2(x, y), Align::Left, label, Size::Small, gpui::rgb(0xF2C230));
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
            match stage.exhibit(vcx, item) {
                Exhibit::File(class) => mark(pt, c, cell * 0.36, class, alpha),
                Exhibit::Problem(problem) => {
                    pt.circle_filled(c, cell * 0.3, Rgba { a: alpha, ..gpui::rgb(problem.color() & 0xFF_FFFF) })
                }
                Exhibit::House(_) => {
                    let house = Rect::from_center_size(c, v2(cell * 0.7, cell * 0.95));
                    pt.rect(house, 1.0, Rgba { a: alpha, ..gpui::rgb(0xC8B89A) });
                }
            }
            rows.push((Rect::from_center_size(c, v2(cell, cell)), PanelHit::Own(OwnHit::Item(item))));
            x += cell + tp::OVERVIEW_GAP;
        }
        self.hits.panel.set(rows);
    }

    /// A click on the overview: an item warps the character there; anywhere else closes it.
    /// (`current`: the level is built for the items shown now.)
    pub(super) fn overview_click(&mut self, p: V2, current: bool) -> Act {
        // The rows hold the items of the last paint's level: none while the list changed since.
        let hit = match self.hits.panel.hit(p) {
            Some(PanelHit::Own(OwnHit::Item(item))) if current => Some(item),
            _ => None,
        };
        if hit.is_some() {
            self.moved_once = true;
        }
        if hit.is_some() || !self.hits.panel.in_frame(p) {
            self.overlay = Overlay::None;
        }
        hit.map_or(Act::None, Act::WarpTo)
    }
}

/// The mark of a file of `class`: its shape in its color.
fn mark(pt: &mut Painter, c: V2, r: f32, class: FileClass, alpha: f32) {
    let color = Rgba { a: alpha, ..mark_color(class) };
    match MarkShape::of(class) {
        MarkShape::Circle => pt.circle_filled(c, r, color),
        MarkShape::Diamond => pt.polygon(
            &[c + v2(0.0, -r * 1.2), c + v2(r * 1.2, 0.0), c + v2(0.0, r * 1.2), c + v2(-r * 1.2, 0.0)],
            color,
        ),
        MarkShape::Square => pt.rect(Rect::from_center_size(c, v2(2.0 * r, 2.0 * r)), 2.0, color),
    }
}
