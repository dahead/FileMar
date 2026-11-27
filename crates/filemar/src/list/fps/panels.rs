//! The panels over the world: "Teleport to" (type part of a name, the matching items of the folder are listed and
//! Enter puts the player in front of the chosen one, in whichever wing it stands), the teleporters (favorite and
//! recent folders) and the inventory (the carried files, dropped here as a copy or a move, or let go). Up/Down,
//! Page Up/Down, Enter and a click choose, Esc closes; typing filters.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::Overlay;
use super::hud::key_label;
use crate::shared::Shared;
use crate::theme::fps as tf;
use crate::theme::mix;
use filemar_core::fps::settings::Action;
use filemar_core::i18n::t;
use filemar_core::tn;
use gpui::{Context, Keystroke, MouseButton, Window};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Find,
    Teleport,
}

enum Hit {
    Item(u32),
    Place(PathBuf),
}

pub(super) struct Finder {
    kind: Kind,
    query: String,
    hits: Vec<Hit>,
    cursor: usize,
    top: usize,
}

impl Finder {
    pub fn new(kind: Kind) -> Self {
        Finder { kind, query: String::new(), hits: Vec::new(), cursor: 0, top: 0 }
    }
}

/// Inventory buttons in the hit list: drop a copy, drop and move, let go.
const DROP_COPY: usize = usize::MAX - 2;
const DROP_MOVE: usize = usize::MAX - 1;
const LET_GO: usize = usize::MAX;

impl FileList {
    /// Fills the open list for its query.
    pub(super) fn fps_refresh_list(&mut self, cx: &gpui::App) {
        let Overlay::List(f) = &mut self.views.fps.overlay else { return };
        let q = f.query.to_lowercase();
        f.hits.clear();
        (f.cursor, f.top) = (0, 0);
        match f.kind {
            Kind::Find => {
                for &i in &self.core.view {
                    if f.hits.len() >= tf::FIND_MAX {
                        break;
                    }
                    if q.is_empty() || self.core.listing.lower(i as usize).contains(&q) {
                        f.hits.push(Hit::Item(i));
                    }
                }
            }
            Kind::Teleport => {
                let shared = Shared::get(cx);
                let favorites = shared.settings.favorites.iter().filter(|x| !x.is_file()).map(|x| x.path());
                let recent = shared.session.recent_folders.0.iter().map(String::as_str);
                for path in favorites.chain(recent) {
                    let p = PathBuf::from(path);
                    let known = f.hits.iter().any(|h| matches!(h, Hit::Place(x) if *x == p));
                    if !known && (q.is_empty() || path.to_lowercase().contains(&q)) {
                        f.hits.push(Hit::Place(p));
                    }
                }
            }
        }
    }

    /// Keys while a panel is open; returns whether they were taken (all but the window's Ctrl and Alt keys).
    pub(super) fn fps_panel_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let key = ks.key.as_str();
        let action = Shared::get(cx).settings.fps.keys.action(key);
        let close = key == "escape";
        match &mut self.views.fps.overlay {
            Overlay::None => return false,
            Overlay::Automap => {
                if close || action == Some(Action::Automap) {
                    self.views.fps.overlay = Overlay::None;
                }
            }
            Overlay::Inventory => match action {
                _ if close => self.views.fps.overlay = Overlay::None,
                Some(Action::Inventory) => self.views.fps.overlay = Overlay::None,
                Some(Action::PickUp) => {
                    self.views.fps.overlay = Overlay::None;
                    self.fps_drop(m.shift, cx);
                }
                _ if key == "delete" => self.fps_empty_inventory(cx),
                _ => {}
            },
            Overlay::List(f) => {
                let n = f.hits.len();
                match key {
                    "escape" => self.views.fps.overlay = Overlay::None,
                    "enter" => {
                        self.fps_choose(None, cx);
                    }
                    "up" => f.cursor = f.cursor.saturating_sub(1),
                    "down" => f.cursor = (f.cursor + 1).min(n.saturating_sub(1)),
                    "pageup" => f.cursor = f.cursor.saturating_sub(tf::LIST_ROWS),
                    "pagedown" => f.cursor = (f.cursor + tf::LIST_ROWS).min(n.saturating_sub(1)),
                    "backspace" => {
                        f.query.pop();
                        self.fps_refresh_list(cx);
                    }
                    _ => {
                        let Some(text) = ks.key_char.as_deref().filter(|t| !t.chars().any(char::is_control)) else {
                            return true;
                        };
                        f.query.push_str(text);
                        self.fps_refresh_list(cx);
                    }
                }
                if let Overlay::List(f) = &mut self.views.fps.overlay {
                    if f.cursor < f.top {
                        f.top = f.cursor;
                    } else if f.cursor >= f.top + tf::LIST_ROWS {
                        f.top = f.cursor + 1 - tf::LIST_ROWS;
                    }
                }
            }
        }
        let _ = window;
        cx.notify();
        true
    }

    /// Chooses the list's row `row` (`None`: the cursor's); returns whether a row was chosen.
    fn fps_choose(&mut self, row: Option<usize>, cx: &mut Context<Self>) -> bool {
        let Overlay::List(f) = std::mem::take(&mut self.views.fps.overlay) else { return false };
        let Some(hit) = f.hits.get(row.unwrap_or(f.cursor)) else {
            self.views.fps.overlay = Overlay::List(f);
            return false;
        };
        match hit {
            Hit::Item(i) => self.fps_teleport_to(*i),
            Hit::Place(p) if *p != self.core.folder => self.navigate(p.clone(), cx),
            Hit::Place(_) => {}
        }
        cx.notify();
        true
    }

    /// A click while a panel is open: on a row or button it acts, outside the panel it closes it.
    pub(super) fn fps_panel_click(&mut self, p: V2, button: MouseButton, clicks: usize, cx: &mut Context<Self>) {
        if matches!(self.views.fps.overlay, Overlay::Automap) {
            return self.fps_automap_click(p, cx);
        }
        let hit = self.views.fps.hud.rows.iter().find(|(r, _)| r.contains(p)).map(|&(_, i)| i);
        match (hit, &self.views.fps.overlay) {
            (None, _) if self.views.fps.hud.panel.contains(p) => {}
            (None, _) => self.views.fps.overlay = Overlay::None,
            (Some(DROP_COPY), _) => self.fps_drop(false, cx),
            (Some(DROP_MOVE), _) => self.fps_drop(true, cx),
            (Some(LET_GO), _) => self.fps_empty_inventory(cx),
            (Some(row), Overlay::List(_)) if button == MouseButton::Left => {
                let _ = clicks;
                self.fps_choose(Some(row), cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// The wheel over an open list scrolls it.
    pub(super) fn fps_panel_scroll(&mut self, lines: f32, cx: &mut Context<Self>) {
        if let Overlay::List(f) = &mut self.views.fps.overlay {
            let max = f.hits.len().saturating_sub(tf::LIST_ROWS);
            let step = (-lines).round() as isize;
            f.top = (f.top as isize + step).clamp(0, max as isize) as usize;
            cx.notify();
        }
    }

    /// The panel's frame in the middle of the view, `rows` rows high below a title.
    fn fps_panel_frame(&mut self, pt: &mut Painter, rows: usize, title: &str) -> Rect {
        let a = self.views.fps.area;
        pt.rect(a, 0.0, tf::SHADE_OVERLAY);
        let h = (rows as f32 + 2.0) * tf::LIST_ROW + 2.0 * tf::PLATE_PAD;
        let w = tf::LIST_W.min(a.width() - 32.0);
        let r = Rect::from_center_size(a.center(), v2(w, h));
        let (fill, text, _) = self.fps_label_colors(pt.cx);
        pt.rect(r, tf::PLATE_RADIUS * 2.0, fill);
        self.views.fps.hud.panel = r;
        pt.text(v2(r.left() + 12.0, r.top() + tf::LIST_ROW * 0.6), Align::Left, title, Size::Map, text);
        r
    }

    pub(super) fn fps_paint_list(&mut self, pt: &mut Painter) {
        let title = match &self.views.fps.overlay {
            Overlay::List(f) if f.kind == Kind::Find => t("fps.teleport_to_item"),
            Overlay::List(_) => t("fps.teleporters"),
            _ => return,
        };
        let r = self.fps_panel_frame(pt, tf::LIST_ROWS + 1, title);
        let Overlay::List(f) = &self.views.fps.overlay else { return };
        let (_, text, dim) = self.fps_label_colors(pt.cx);
        let mut y = r.top() + tf::LIST_ROW * 1.6;
        let query = if f.query.is_empty() { t("fps.type_to_filter").to_owned() } else { format!("{}▏", f.query) };
        pt.text(v2(r.left() + 12.0, y), Align::Left, &query, Size::Body, if f.query.is_empty() { dim } else { text });
        y += tf::LIST_ROW;
        let mut rows = Vec::new();
        let hover = mix(self.core.palette.accent, tf::PLATE_SOLID, 0.45);
        for (k, hit) in f.hits.iter().enumerate().skip(f.top).take(tf::LIST_ROWS) {
            let row =
                Rect::from_min_size(v2(r.left() + 6.0, y - tf::LIST_ROW / 2.0), v2(r.width() - 12.0, tf::LIST_ROW));
            if k == f.cursor {
                pt.rect(row, tf::PLATE_RADIUS, hover);
            }
            let (name, detail) = match hit {
                Hit::Item(i) => (self.display_name(*i as usize).to_owned(), String::new()),
                Hit::Place(p) => (self.fps_folder_name(p), p.to_string_lossy().into_owned()),
            };
            let (line, _) = pt.name_line_in(&name, Size::Body, text, row.width() * 0.45);
            pt.line(&line, row.left() + 6.0, y, Size::Body);
            if !detail.is_empty() {
                let (line, _) = pt.name_line_in(&detail, Size::Small, dim, row.width() * 0.5);
                pt.line(&line, row.right() - 6.0 - f32::from(line.width()), y, Size::Small);
            }
            rows.push((row, k));
            y += tf::LIST_ROW;
        }
        if f.hits.is_empty() {
            pt.text(v2(r.center().x, y), Align::Center, t("fps.no_matches"), Size::Body, dim);
        }
        self.views.fps.hud.rows = rows;
    }

    pub(super) fn fps_paint_inventory(&mut self, pt: &mut Painter) {
        let n = self.views.fps.inventory.len();
        let shown = n.clamp(1, tf::LIST_ROWS - 2);
        let r = self.fps_panel_frame(pt, shown + 2, &tn!("fps.inventory_title", n, n));
        let (_, text, dim) = self.fps_label_colors(pt.cx);
        let mut y = r.top() + tf::LIST_ROW * 1.6;
        if n == 0 {
            pt.text(v2(r.center().x, y), Align::Center, t("fps.inventory_empty"), Size::Body, dim);
        }
        for path in self.views.fps.inventory.iter().take(shown) {
            let (line, _) = pt.name_line_in(&path.to_string_lossy(), Size::Body, text, r.width() - 24.0);
            pt.line(&line, r.left() + 12.0, y, Size::Body);
            y += tf::LIST_ROW;
        }
        if n > shown {
            pt.text(v2(r.left() + 12.0, y), Align::Left, &format!("+{}", n - shown), Size::Small, dim);
        }
        let mut rows = Vec::new();
        if n > 0 {
            let key = key_label(pt.cx, Action::PickUp);
            let buttons = [
                (format!("{}  {key}", t("fps.drop_copy")), DROP_COPY),
                (format!("{}  Shift+{key}", t("fps.drop_move")), DROP_MOVE),
                (format!("{}  Del", t("fps.let_go")), LET_GO),
            ];
            let by = r.bottom() - tf::LIST_ROW;
            let bw = (r.width() - 24.0 - 2.0 * 8.0) / 3.0;
            for (k, (label, id)) in buttons.iter().enumerate() {
                let b = Rect::from_min_size(v2(r.left() + 12.0 + k as f32 * (bw + 8.0), by - 12.0), v2(bw, 24.0));
                pt.rect(b, tf::PLATE_RADIUS, mix(self.core.palette.accent, tf::PLATE_SOLID, 0.35));
                pt.text(b.center(), Align::Center, label, Size::Small, tf::WHITE);
                rows.push((b, *id));
            }
        }
        self.views.fps.hud.rows = rows;
    }
}
