//! The automap: the room from above (walls, the doors in their kinds' colors, the files as dots, tagged ones in the
//! accent, the player as an arrow) and beside it the folders walked through as a tree, the shown one marked. A
//! click on a door walks through it, a click on a folder of the tree travels there.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::art::DoorKind;
use super::{Overlay, Target};
use crate::theme::fps as tf;
use filemar_core::fps::room::Cell;
use filemar_core::i18n::t;
use gpui::Rgba;

const WALL: Rgba = Rgba { r: 0.55, g: 0.57, b: 0.6, a: 1.0 };
const FLOOR: Rgba = Rgba { r: 0.12, g: 0.13, b: 0.15, a: 1.0 };
const FILE: Rgba = Rgba { r: 0.85, g: 0.86, b: 0.88, a: 1.0 };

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

impl FileList {
    /// The room plan's square of cell `(x, y)` (the plan fills `area` as large as fits).
    fn fps_map_geometry(&self) -> (Rect, f32) {
        let a = self.fps.area.shrink2(v2(tf::MAP_MARGIN, tf::MAP_MARGIN));
        let plan =
            Rect::from_min_max(a.min, v2((a.right() - tf::MAP_TREE_W - tf::MAP_MARGIN).max(a.left()), a.bottom()));
        let r = &self.fps.room;
        let cell = (plan.width() / r.w.max(1) as f32).min(plan.height() / r.h.max(1) as f32).max(1.0);
        let size = v2(cell * r.w as f32, cell * r.h as f32);
        (Rect::from_center_size(plan.center(), size), cell)
    }

    pub(super) fn fps_paint_automap(&mut self, pt: &mut Painter) {
        pt.rect(self.fps.area, 0.0, Rgba { a: 0.85, ..tf::PLATE_SOLID });
        let (plan, cell) = self.fps_map_geometry();
        let r = &self.fps.room;
        pt.rect(plan, 0.0, FLOOR);
        let at = |x: f32, y: f32| v2(plan.left() + x * cell, plan.top() + y * cell);
        let mut rows = Vec::new();
        for y in 0..r.h {
            for x in 0..r.w {
                let sq = Rect::from_min_size(at(x as f32, y as f32), v2(cell, cell));
                match r.cell(x, y) {
                    Cell::Floor => {}
                    Cell::Wall => pt.rect(sq, 0.0, WALL),
                    Cell::Door(d) => {
                        pt.rect(sq, 0.0, door_color(self.fps_door_kind(d as usize)));
                        rows.push((sq, d as usize));
                    }
                }
            }
        }
        for s in &r.spots {
            let color = if self.sel.is_selected(s.item) { self.palette.accent } else { FILE };
            pt.circle_filled(at(s.x, s.y), (cell * 0.22).max(2.0), color);
        }
        let p = self.fps.player;
        let (dx, dy) = p.dir();
        let c = at(p.x, p.y);
        let k = (cell * 0.6).max(6.0);
        let arrow = [
            c + v2(dx * k, dy * k),
            c + v2(-dx * k * 0.6 - dy * k * 0.5, -dy * k * 0.6 + dx * k * 0.5),
            c + v2(-dx * k * 0.6 + dy * k * 0.5, -dy * k * 0.6 - dx * k * 0.5),
        ];
        pt.polygon(&arrow, self.palette.accent);
        self.fps.hud.rows = rows;
        self.fps_paint_visited(pt);
    }

    /// The visited folders as an indented tree on the right.
    fn fps_paint_visited(&mut self, pt: &mut Painter) {
        let a = self.fps.area.shrink2(v2(tf::MAP_MARGIN, tf::MAP_MARGIN));
        let col = Rect::from_min_max(v2(a.right() - tf::MAP_TREE_W, a.top()), a.max);
        let (_, text, dim) = self.fps_label_colors(pt.cx);
        pt.text(v2(col.left(), col.top() + tf::MAP_ROW / 2.0), Align::Left, t("fps.visited"), Size::Map, text);
        let mut visited = self.fps.visited.clone();
        visited.sort();
        let depth = |p: &std::path::Path| p.components().count();
        let base = visited.iter().map(|p| depth(p)).min().unwrap_or(0);
        let fit = ((col.height() / tf::MAP_ROW) as usize).saturating_sub(1).max(1);
        let here = visited.iter().position(|p| *p == self.folder).unwrap_or(0);
        let first = here.saturating_sub(fit / 2).min(visited.len().saturating_sub(fit));
        let mut places = Vec::new();
        let mut y = col.top() + tf::MAP_ROW * 1.5;
        for p in visited.iter().skip(first).take(fit) {
            let indent = (depth(p) - base).min(12) as f32 * 12.0;
            let row = Rect::from_min_size(v2(col.left(), y - tf::MAP_ROW / 2.0), v2(col.width(), tf::MAP_ROW));
            let current = *p == self.folder;
            if current {
                pt.rect(row, tf::PLATE_RADIUS, crate::theme::mix(self.palette.accent, tf::PLATE_SOLID, 0.45));
            }
            let name = self.fps_folder_name(p);
            let (line, _) =
                pt.name_line_in(&name, Size::Body, if current { text } else { dim }, col.width() - indent - 8.0);
            pt.line(&line, row.left() + 4.0 + indent, y, Size::Body);
            places.push((row, p.clone()));
            y += tf::MAP_ROW;
        }
        self.fps.hud.places = places;
    }

    /// A click on the automap: a door walks through it, a visited folder travels there, elsewhere closes the map.
    pub(super) fn fps_automap_click(&mut self, p: V2, cx: &mut gpui::Context<Self>) {
        self.fps.overlay = Overlay::None;
        if let Some((_, path)) = self.fps.hud.places.iter().find(|(r, _)| r.contains(p)).cloned() {
            if path != self.folder {
                self.navigate(path, cx);
            }
            return cx.notify();
        }
        if let Some(&(_, d)) = self.fps.hud.rows.iter().find(|(r, _)| r.contains(p)) {
            self.fps.aim = Some(Target::Door(d as u16));
            self.fps_use(cx);
        }
        cx.notify();
    }
}
