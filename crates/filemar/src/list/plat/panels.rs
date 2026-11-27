//! The panels over the level: "Warp to" (type part of a name, the matching items of the folder are listed and Enter
//! puts the character next to the chosen one, in whichever part it stands), fast travel (favorite and recent
//! folders) and the backpack (the carried files, dropped as a copy or a move, thrown into the trash, or let go).
//! Up/Down, Page Up/Down, Enter and a click choose, Esc closes; typing filters. The world map and the overview are
//! in `map`.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::Overlay;
use super::hud::key_label;
use crate::shared::Shared;
use crate::theme::mix;
use crate::theme::plat as tp;
use filemar_core::i18n::t;
use filemar_core::plat::settings::Action;
use filemar_core::tn;
use gpui::{Context, Keystroke, MouseButton};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Find,
    Travel,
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

/// Backpack buttons in the hit list: empty here as a copy, as a move, let go.
const THROW_AWAY: usize = usize::MAX - 3;
const DROP_COPY: usize = usize::MAX - 2;
const DROP_MOVE: usize = usize::MAX - 1;
const LET_GO: usize = usize::MAX;

impl FileList {
    /// Fills the open list for its query.
    pub(super) fn plat_refresh_list(&mut self, cx: &gpui::App) {
        let Overlay::List(f) = &mut self.views.plat.overlay else { return };
        let q = f.query.to_lowercase();
        f.hits.clear();
        (f.cursor, f.top) = (0, 0);
        match f.kind {
            Kind::Find => {
                for &i in &self.core.view {
                    if f.hits.len() >= tp::FIND_MAX {
                        break;
                    }
                    if q.is_empty() || self.core.listing.lower(i as usize).contains(&q) {
                        f.hits.push(Hit::Item(i));
                    }
                }
            }
            Kind::Travel => {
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
    pub(super) fn plat_panel_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let key = ks.key.as_str();
        let action = Shared::get(cx).settings.plat.keys.action(key);
        let close = key == "escape";
        match &mut self.views.plat.overlay {
            Overlay::None => return false,
            Overlay::Map | Overlay::Overview => {
                let own = matches!(
                    (&self.views.plat.overlay, action),
                    (Overlay::Map, Some(Action::Map)) | (Overlay::Overview, Some(Action::Overview))
                );
                if close || own {
                    self.views.plat.overlay = Overlay::None;
                }
            }
            Overlay::Backpack => match action {
                _ if close => self.views.plat.overlay = Overlay::None,
                Some(Action::Backpack) => self.views.plat.overlay = Overlay::None,
                Some(Action::PickUp | Action::Drop) => {
                    self.views.plat.overlay = Overlay::None;
                    self.plat_drop(m.shift, cx);
                }
                Some(Action::Discard) => {
                    self.views.plat.overlay = Overlay::None;
                    self.plat_discard(cx);
                }
                _ if key == "delete" => self.plat_empty_backpack(cx),
                _ => {}
            },
            Overlay::List(f) => {
                let n = f.hits.len();
                match key {
                    "escape" => self.views.plat.overlay = Overlay::None,
                    "enter" => {
                        self.plat_choose(None, cx);
                    }
                    "up" => f.cursor = f.cursor.saturating_sub(1),
                    "down" => f.cursor = (f.cursor + 1).min(n.saturating_sub(1)),
                    "pageup" => f.cursor = f.cursor.saturating_sub(tp::LIST_ROWS),
                    "pagedown" => f.cursor = (f.cursor + tp::LIST_ROWS).min(n.saturating_sub(1)),
                    "backspace" => {
                        f.query.pop();
                        self.plat_refresh_list(cx);
                    }
                    _ => {
                        let Some(text) = ks.key_char.as_deref().filter(|t| !t.chars().any(char::is_control)) else {
                            return true;
                        };
                        f.query.push_str(text);
                        self.plat_refresh_list(cx);
                    }
                }
                if let Overlay::List(f) = &mut self.views.plat.overlay {
                    if f.cursor < f.top {
                        f.top = f.cursor;
                    } else if f.cursor >= f.top + tp::LIST_ROWS {
                        f.top = f.cursor + 1 - tp::LIST_ROWS;
                    }
                }
            }
        }
        cx.notify();
        true
    }

    /// Chooses the list's row `row` (`None`: the cursor's).
    fn plat_choose(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let Overlay::List(f) = std::mem::take(&mut self.views.plat.overlay) else { return };
        let Some(hit) = f.hits.get(row.unwrap_or(f.cursor)) else {
            self.views.plat.overlay = Overlay::List(f);
            return;
        };
        match hit {
            Hit::Item(i) => self.plat_warp_to(*i, cx),
            Hit::Place(p) if *p != self.core.folder => self.navigate(p.clone(), cx),
            Hit::Place(_) => {}
        }
        self.views.plat.moved_once = true;
        cx.notify();
    }

    /// A click while a panel is open: on a row or button it acts, outside the panel it closes it.
    pub(super) fn plat_panel_click(&mut self, p: V2, button: MouseButton, cx: &mut Context<Self>) {
        match self.views.plat.overlay {
            Overlay::Map => return self.plat_map_click(p, cx),
            Overlay::Overview => return self.plat_overview_click(p, cx),
            _ => {}
        }
        let hit = self.views.plat.hud.rows.iter().find(|(r, _)| r.contains(p)).map(|&(_, i)| i);
        match (hit, &self.views.plat.overlay) {
            (None, _) if self.views.plat.hud.panel.contains(p) => {}
            (None, _) => self.views.plat.overlay = Overlay::None,
            (Some(DROP_COPY), _) => self.plat_drop(false, cx),
            (Some(DROP_MOVE), _) => self.plat_drop(true, cx),
            (Some(LET_GO), _) => self.plat_empty_backpack(cx),
            (Some(THROW_AWAY), _) => {
                self.views.plat.overlay = Overlay::None;
                self.plat_discard(cx);
            }
            (Some(row), Overlay::List(_)) if button == MouseButton::Left => self.plat_choose(Some(row), cx),
            _ => {}
        }
        cx.notify();
    }

    /// The wheel over an open list scrolls it.
    pub(super) fn plat_panel_scroll(&mut self, lines: f32, cx: &mut Context<Self>) {
        if let Overlay::List(f) = &mut self.views.plat.overlay {
            let max = f.hits.len().saturating_sub(tp::LIST_ROWS);
            let step = (-lines).round() as isize;
            f.top = (f.top as isize + step).clamp(0, max as isize) as usize;
            cx.notify();
        }
    }

    /// The panel's frame in the middle of the view, `rows` rows high below a title.
    pub(super) fn plat_panel_frame(&mut self, pt: &mut Painter, rows: usize, title: &str, width: f32) -> Rect {
        let a = self.views.plat.area;
        pt.rect(a, 0.0, tp::SHADE);
        let h = ((rows as f32 + 2.0) * tp::LIST_ROW + 2.0 * tp::PLATE_PAD).min(a.height() - 16.0);
        let w = width.min(a.width() - 32.0);
        let r = Rect::from_center_size(a.center(), v2(w, h));
        let (fill, text, _) = self.plat_label_colors(pt.cx);
        pt.rect(r, tp::PLATE_RADIUS * 2.0, gpui::Rgba { a: fill.a.max(0.94), ..fill });
        self.views.plat.hud.panel = r;
        pt.text(v2(r.left() + 12.0, r.top() + tp::LIST_ROW * 0.6), Align::Left, title, Size::Map, text);
        r
    }

    pub(super) fn plat_paint_list(&mut self, pt: &mut Painter) {
        let title = match &self.views.plat.overlay {
            Overlay::List(f) if f.kind == Kind::Find => t("plat.warp_to"),
            Overlay::List(_) => t("plat.fast_travel"),
            _ => return,
        };
        let r = self.plat_panel_frame(pt, tp::LIST_ROWS + 1, title, tp::LIST_W);
        let Overlay::List(f) = &self.views.plat.overlay else { return };
        let (_, text, dim) = self.plat_label_colors(pt.cx);
        let mut y = r.top() + tp::LIST_ROW * 1.6;
        let query = if f.query.is_empty() { t("plat.type_to_filter").to_owned() } else { format!("{}▏", f.query) };
        pt.text(v2(r.left() + 12.0, y), Align::Left, &query, Size::Body, if f.query.is_empty() { dim } else { text });
        y += tp::LIST_ROW;
        let mut rows = Vec::new();
        let hover = mix(self.core.palette.accent, tp::PLATE_SOLID, 0.45);
        for (k, hit) in f.hits.iter().enumerate().skip(f.top).take(tp::LIST_ROWS) {
            let row =
                Rect::from_min_size(v2(r.left() + 6.0, y - tp::LIST_ROW / 2.0), v2(r.width() - 12.0, tp::LIST_ROW));
            if k == f.cursor {
                pt.rect(row, tp::PLATE_RADIUS, hover);
            }
            let (name, detail) = match hit {
                Hit::Item(i) => (self.display_name(*i as usize).to_owned(), String::new()),
                Hit::Place(p) => (self.plat_folder_name(p), p.to_string_lossy().into_owned()),
            };
            let (line, _) = pt.name_line_in(&name, Size::Body, text, row.width() * 0.45);
            pt.line(&line, row.left() + 6.0, y, Size::Body);
            if !detail.is_empty() {
                let (line, _) = pt.name_line_in(&detail, Size::Small, dim, row.width() * 0.5);
                pt.line(&line, row.right() - 6.0 - f32::from(line.width()), y, Size::Small);
            }
            rows.push((row, k));
            y += tp::LIST_ROW;
        }
        if f.hits.is_empty() {
            pt.text(v2(r.center().x, y), Align::Center, t("plat.no_matches"), Size::Body, dim);
        }
        self.views.plat.hud.rows = rows;
    }

    pub(super) fn plat_paint_backpack(&mut self, pt: &mut Painter) {
        let n = self.views.plat.backpack.len();
        let shown = n.clamp(1, tp::LIST_ROWS - 2);
        let r = self.plat_panel_frame(pt, shown + 2, &tn!("plat.backpack_title", n, n), tp::LIST_W);
        let (_, text, dim) = self.plat_label_colors(pt.cx);
        let mut y = r.top() + tp::LIST_ROW * 1.6;
        if n == 0 {
            pt.text(v2(r.center().x, y), Align::Center, t("plat.backpack_empty"), Size::Body, dim);
        }
        for path in self.views.plat.backpack.iter().take(shown) {
            let (line, _) = pt.name_line_in(&path.to_string_lossy(), Size::Body, text, r.width() - 24.0);
            pt.line(&line, r.left() + 12.0, y, Size::Body);
            y += tp::LIST_ROW;
        }
        if n > shown {
            pt.text(v2(r.left() + 12.0, y), Align::Left, &format!("+{}", n - shown), Size::Small, dim);
        }
        let mut rows = Vec::new();
        if n > 0 {
            let key = key_label(pt.cx, Action::Drop);
            let buttons = [
                (format!("{}  {key}", t("plat.drop_copy")), DROP_COPY),
                (format!("{}  Shift+{key}", t("plat.drop_move")), DROP_MOVE),
                (format!("{}  {}", t("plat.throw_away"), key_label(pt.cx, Action::Discard)), THROW_AWAY),
                (format!("{}  Del", t("plat.let_go")), LET_GO),
            ];
            let by = r.bottom() - tp::LIST_ROW;
            let bw = (r.width() - 24.0 - 3.0 * 8.0) / buttons.len() as f32;
            for (k, (label, id)) in buttons.iter().enumerate() {
                let b = Rect::from_min_size(v2(r.left() + 12.0 + k as f32 * (bw + 8.0), by - 12.0), v2(bw, 24.0));
                pt.rect(b, tp::PLATE_RADIUS, mix(self.core.palette.accent, tp::PLATE_SOLID, 0.35));
                pt.text(b.center(), Align::Center, label, Size::Small, tp::WHITE);
                rows.push((b, *id));
            }
        }
        self.views.plat.hud.rows = rows;
    }
}
