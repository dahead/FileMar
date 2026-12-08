//! The automap: the room from above (walls, the floor lighter where it lies higher, the doors in their kinds' colors
//! with their folders' names, the files as dots in their kind's color, tagged ones in the accent with a ring, the
//! zones' names, the player as an arrow with the field of view) and beside it the folders walked through as a tree,
//! the shown one marked. A click on a door walks through it, a click on a folder of the tree travels there.

use super::Overlay;
use super::art::DoorKind;
use super::hud::FpsHud;
use super::hud::OwnHit;
use super::labels::label_colors;
use super::level::Level;
use crate::model::{Cell, DoorIx, Facing, Opening, Player, Room};
use crate::theme as tf;
use filemar_fs::path::Place;
use filemar_fs::tree::FileClass;
use filemar_i18n::t;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::explore::panel::PanelHit;
use filemar_view::explore::plate::Plate;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use filemar_view::view_parts;
use gpui::Rgba;

const WALL: Rgba = Rgba { r: 0.55, g: 0.57, b: 0.6, a: 1.0 };
/// The floor at the gallery's depth and at the landing's height.
const FLOOR_LOW: Rgba = Rgba { r: 0.08, g: 0.09, b: 0.1, a: 1.0 };
const FLOOR_HIGH: Rgba = Rgba { r: 0.24, g: 0.25, b: 0.28, a: 1.0 };

/// The dot color of a file standing in the zone of class `zone`.
fn zone_color(zone: FileClass) -> Rgba {
    let c = |r: f32, g: f32, b: f32| Rgba { r, g, b, a: 1.0 };
    match zone {
        FileClass::Document => c(0.9, 0.9, 0.86),
        FileClass::Code => c(0.4, 0.75, 1.0),
        FileClass::Image => c(0.45, 0.85, 0.45),
        FileClass::Audio => c(0.75, 0.55, 0.95),
        FileClass::Video => c(0.3, 0.85, 0.9),
        FileClass::Archive => c(0.9, 0.6, 0.3),
        FileClass::Binary => c(0.95, 0.45, 0.4),
        FileClass::Other => c(0.6, 0.62, 0.66),
    }
}

fn door_color(kind: DoorKind) -> Rgba {
    let c = |r: f32, g: f32, b: f32| Rgba { r, g, b, a: 1.0 };
    match kind {
        DoorKind::Folder => c(0.62, 0.4, 0.2),
        DoorKind::Secret => c(0.4, 0.4, 0.42),
        DoorKind::Portal => c(0.7, 0.45, 0.95),
        DoorKind::Elevator => c(0.75, 0.78, 0.82),
        DoorKind::Exit => tf::EXIT_SIGN,
        DoorKind::Wing | DoorKind::Back => tf::WING_SIGN,
    }
}

/// The room plan's rectangle in `area` (as large as fits beside the tree) and the side of a cell's square.
fn map_geometry(area: Rect, r: &Room) -> (Rect, f32) {
    let a = area.shrink2(v2(tf::MAP_MARGIN, tf::MAP_MARGIN));
    let plan = Rect::from_min_max(a.min, v2((a.right() - tf::MAP_TREE_W - tf::MAP_MARGIN).max(a.left()), a.bottom()));
    let cell = (plan.width() / r.w().max(1) as f32).min(plan.height() / r.h().max(1) as f32).max(1.0);
    let size = v2(cell * r.w() as f32, cell * r.h() as f32);
    (Rect::from_center_size(plan.center(), size), cell)
}

impl FpsHud {
    /// The automap over `area`: `level`'s room with player `p`, and the visited folders.
    pub(crate) fn paint_automap(
        &mut self,
        vcx: &mut ViewMut<'_>,
        pt: &mut Painter,
        area: Rect,
        level: &Level,
        p: Player,
    ) {
        pt.rect(area, 0.0, Rgba { a: 0.85, ..tf::PLATE_SOLID });
        let r = &level.room;
        let (plan, cell) = map_geometry(area, r);
        let at = |x: f32, y: f32| v2(plan.left() + x * cell, plan.top() + y * cell);
        let mut rows = Vec::new();
        for y in 0..r.h() {
            for x in 0..r.w() {
                let sq = Rect::from_min_size(at(x as f32, y as f32), v2(cell, cell));
                match r.cell(x, y) {
                    Cell::Floor => {
                        let k = ((r.floor_at(x, y) + 1.0) / 1.6).clamp(0.0, 1.0);
                        pt.rect(sq, 0.0, filemar_ui_base::theme::mix(FLOOR_HIGH, FLOOR_LOW, k));
                    }
                    Cell::Wall => pt.rect(sq, 0.0, WALL),
                    Cell::Door(d) => {
                        let Some(door) = r.door(d) else { continue };
                        pt.rect(sq, 0.0, door_color(level.door_kind(&vcx.read(), door.opening)));
                        rows.push((sq, PanelHit::Own(OwnHit::Door(d))));
                    }
                }
            }
        }
        let dot = (cell * 0.22).max(2.0);
        for s in r.spots() {
            let c = at(s.x, s.y);
            if vcx.core.sel().is_selected(s.item) {
                pt.circle_filled(c, dot * 1.7, vcx.core.palette().accent);
            }
            pt.circle_filled(c, dot, zone_color(s.zone));
        }
        paint_map_names(&vcx.read(), pt, level, plan, cell);
        let (dx, dy) = p.dir();
        let c = at(p.x(), p.y());
        let half = (super::PREFS.get(&vcx.host().settings(pt.cx).views).fov as f32).to_radians() / 2.0;
        let reach = cell * 6.0;
        let ray = |a: f32| c + v2((p.angle() + a).cos() * reach, (p.angle() + a).sin() * reach);
        let cone = [c, ray(-half), ray(-half / 3.0), ray(half / 3.0), ray(half)];
        pt.polygon(&cone, Rgba { a: 0.18, ..vcx.core.palette().accent });
        let k = (cell * 0.6).max(6.0);
        let arrow = [
            c + v2(dx * k, dy * k),
            c + v2(-dx * k * 0.6 - dy * k * 0.5, -dy * k * 0.6 + dx * k * 0.5),
            c + v2(-dx * k * 0.6 + dy * k * 0.5, -dy * k * 0.6 - dx * k * 0.5),
        ];
        pt.polygon(&arrow, vcx.core.palette().accent);
        self.hud.panel.set(rows);
        self.paint_visited(vcx, pt, area);
    }

    /// The visited folders as an indented tree on the right.
    fn paint_visited(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, area: Rect) {
        let a = area.shrink2(v2(tf::MAP_MARGIN, tf::MAP_MARGIN));
        let col = Rect::from_min_max(v2(a.right() - tf::MAP_TREE_W, a.top()), a.max);
        let Plate { text, dim, .. } = label_colors(vcx.host().settings(pt.cx));
        pt.text(v2(col.left(), col.top() + tf::MAP_ROW / 2.0), Align::Left, t("fps.visited"), Size::Map, text);
        // In the order of their text forms, indented by how deep that lies.
        let mut visited: Vec<(std::path::PathBuf, &Place)> = self.visited.iter().map(|p| (p.to_path(), p)).collect();
        visited.sort_by(|a, b| a.0.cmp(&b.0));
        let depth = |p: &std::path::Path| p.components().count();
        let base = visited.iter().map(|(p, _)| depth(p)).min().unwrap_or(0);
        let fit = ((col.height() / tf::MAP_ROW) as usize).saturating_sub(1).max(1);
        let here = visited.iter().position(|(_, p)| Some(*p) == vcx.core.place()).unwrap_or(0);
        let first = here.saturating_sub(fit / 2).min(visited.len().saturating_sub(fit));
        let mut places = Vec::new();
        let mut y = col.top() + tf::MAP_ROW * 1.5;
        for (path, p) in visited.iter().skip(first).take(fit) {
            let indent = (depth(path) - base).min(12) as f32 * 12.0;
            let row = Rect::from_min_size(v2(col.left(), y - tf::MAP_ROW / 2.0), v2(col.width(), tf::MAP_ROW));
            let current = Some(*p) == vcx.core.place();
            if current {
                pt.rect(
                    row,
                    tf::PLATE_RADIUS,
                    filemar_ui_base::theme::mix(vcx.core.palette().accent, tf::PLATE_SOLID, 0.45),
                );
            }
            let name = view_parts::place_name(p, vcx.host(), pt.cx);
            let (line, _) =
                pt.name_line_in(&name, Size::Body, if current { text } else { dim }, col.width() - indent - 8.0);
            pt.line(&line, row.left() + 4.0 + indent, y, Size::Body);
            places.push((row, (*p).clone()));
            y += tf::MAP_ROW;
        }
        self.hud.places = places;
    }

    /// A click on the automap closes it: a visited folder travels there; returns the door clicked (walked
    /// through by the caller).
    pub(crate) fn automap_click(&mut self, vcx: &mut ViewMut<'_>, p: V2) -> Option<DoorIx> {
        self.overlay = Overlay::None;
        if let Some((_, place)) = self.hud.places.iter().find(|(r, _)| r.contains(p)).cloned() {
            if Some(&place) != vcx.core.place() {
                vcx.request(ListRequest::Navigate { place, reselect: None });
            }
            return None;
        }
        match self.hud.panel.hit(p) {
            Some(PanelHit::Own(OwnHit::Door(d))) => Some(d),
            Some(PanelHit::Row(_) | PanelHit::Drop(_) | PanelHit::LetGo) | None => None,
        }
    }
}

/// The folders' names at their doors (inside the room, staggered on the far wall) and the zones' names.
fn paint_map_names(vcx: &ViewRead<'_>, pt: &mut Painter, level: &Level, plan: Rect, cell: f32) {
    if cell < tf::MAP_NAMES_CELL {
        return;
    }
    let Plate { text, .. } = label_colors(vcx.host().settings(pt.cx));
    let r = &level.room;
    let at = |x: f32, y: f32| v2(plan.left() + x * cell, plan.top() + y * cell);
    for (k, (_, d)) in r.doors().enumerate() {
        let name = match d.opening {
            Opening::Folder(i) => vcx.display_name(i).to_owned(),
            Opening::Wing(w) => level.wing_range(vcx, w),
            Opening::Exit | Opening::Back => continue,
        };
        let room = match d.facing {
            Facing::North | Facing::South => 4.0 * cell,
            Facing::East | Facing::West => 7.0 * cell,
        };
        let (line, _) = pt.name_line_in(&name, Size::Small, text, room);
        let width = f32::from(line.width());
        let c = at(d.at.x as f32 + 0.5, d.at.y as f32 + 0.5);
        let (x, y) = match d.facing {
            Facing::East => (c.x + cell * 0.8, c.y),
            Facing::West => (c.x - cell * 0.8 - width, c.y),
            Facing::North | Facing::South => (c.x - width / 2.0, c.y + cell * if k % 2 == 0 { 0.9 } else { 1.6 }),
        };
        let bg = Rect::from_min_size(v2(x - 3.0, y - tf::MAP_ROW / 2.0 + 3.0), v2(width + 6.0, tf::MAP_ROW - 6.0));
        pt.rect(bg, tf::PLATE_RADIUS, tf::PLATE);
        pt.line(&line, x, y, Size::Small);
    }
    for sign in r.signs() {
        let label = t(super::labels::zone_name(sign.zone));
        let c = at(sign.x, sign.y);
        pt.text(c, Align::Center, label, Size::Small, tf::ZONE_SIGN);
    }
}
