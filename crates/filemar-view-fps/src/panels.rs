//! The panels over the world: "Teleport to" (type part of a name, the matching items of the folder are listed and
//! Enter puts the player in front of the chosen one, in whichever wing it stands), the teleporters (favorite and
//! recent folders) and the inventory (the carried files, dropped here as a copy or a move, or let go). Up/Down,
//! Page Up/Down, Enter and a click choose, Esc closes; typing filters.

use super::hud::{FpsHud, key_label};
use super::labels::label_colors;
use super::pack::Pack;
use super::{Fps, Overlay, Target};
use crate::model::Action;
use crate::theme as tf;
use filemar_core::keys::Key;
use filemar_fs::listing::ItemIx;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::t;
use filemar_i18n::tn;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::mix;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_host::ViewHost;
use filemar_view::view_parts::{FinderKey, FinderStyle, Found, Source};
use gpui::{App, Keystroke, MouseButton};

/// The look of the list panel's rows.
const STYLE: FinderStyle = FinderStyle {
    row: tf::LIST_ROW,
    rows: tf::LIST_ROWS,
    max: tf::FIND_MAX,
    radius: tf::PLATE_RADIUS,
    solid: tf::PLATE_SOLID,
};

/// Inventory buttons in the hit list: drop a copy, drop and move, let go.
const DROP_COPY: usize = usize::MAX - 2;
const DROP_MOVE: usize = usize::MAX - 1;
const LET_GO: usize = usize::MAX;

impl Fps {
    /// Keys while a panel is open; returns whether they were taken (all but the window's Ctrl and Alt keys).
    pub(crate) fn panel_key(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke, cx: &mut App) -> bool {
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let action = super::PREFS.get(&vcx.host().settings(cx).views).keys.action(&ks.key);
        let key = Key::of(ks);
        let close = key == Some(Key::Escape);
        match &mut self.screen.overlay {
            Overlay::None => return false,
            Overlay::Automap => {
                if close || action == Some(Action::Automap) {
                    self.screen.overlay = Overlay::None;
                }
            }
            Overlay::Inventory => match action {
                _ if close => self.screen.overlay = Overlay::None,
                Some(Action::Inventory) => self.screen.overlay = Overlay::None,
                Some(Action::PickUp) => {
                    self.screen.overlay = Overlay::None;
                    let mode = if m.shift { TransferMode::Move } else { TransferMode::Copy };
                    self.pack.drop(vcx, mode, &mut self.screen);
                }
                _ if key == Some(Key::Delete) => self.pack.empty(vcx, &mut self.screen),
                _ => {}
            },
            Overlay::List(f) => match f.key(ks, &vcx.read(), &STYLE, cx) {
                FinderKey::Close => self.screen.overlay = Overlay::None,
                FinderKey::Choose => {
                    if let Some(item) = self.screen.choose(vcx, None) {
                        self.teleport_to(vcx, item);
                    }
                }
                FinderKey::Changed => {}
                FinderKey::Ignored => return true,
            },
        }
        vcx.notify();
        true
    }

    /// A click while a panel is open: on a row or button it acts, outside the panel it closes it.
    pub(crate) fn panel_click(&mut self, vcx: &mut ViewMut<'_>, p: V2, button: MouseButton, cx: &mut App) {
        if matches!(self.screen.overlay, Overlay::Automap) {
            if let Some(d) = self.screen.automap_click(vcx, p) {
                self.arms.aim = Some(Target::Door(d));
                self.use_aimed(vcx, cx);
            }
            return vcx.notify();
        }
        let hit = self.screen.hud.rows.iter().find(|(r, _)| r.contains(p)).map(|&(_, i)| i);
        match (hit, &self.screen.overlay) {
            (None, _) if self.screen.hud.panel.contains(p) => {}
            (None, _) => self.screen.overlay = Overlay::None,
            (Some(DROP_COPY), _) => self.pack.drop(vcx, TransferMode::Copy, &mut self.screen),
            (Some(DROP_MOVE), _) => self.pack.drop(vcx, TransferMode::Move, &mut self.screen),
            (Some(LET_GO), _) => self.pack.empty(vcx, &mut self.screen),
            (Some(row), Overlay::List(_)) if button == MouseButton::Left => {
                if let Some(item) = self.screen.choose(vcx, Some(row)) {
                    self.teleport_to(vcx, item);
                }
            }
            _ => {}
        }
        vcx.notify();
    }
}

impl FpsHud {
    /// Opens a panel over the world (the pointer goes free, the walking keys let go: `held`); the same panel again
    /// closes it.
    pub(crate) fn open(&mut self, vcx: &mut ViewMut<'_>, overlay: Overlay, held: &mut u32, cx: &App) {
        // The next frame frees the pointer (a panel is used with it).
        *held = 0;
        self.overlay = if self.overlay.closed_by(&overlay) { Overlay::None } else { overlay };
        self.refresh_list(vcx, cx);
        vcx.notify();
    }

    /// Fills the open list for its query.
    fn refresh_list(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        if let Overlay::List(f) = &mut self.overlay {
            f.fill(&vcx.read(), &STYLE, cx);
        }
    }

    /// Chooses the list's row `row` (`None`: the cursor's) and closes it: a place is gone to, an item is returned
    /// for the player to be put in front of it.
    fn choose(&mut self, vcx: &mut ViewMut<'_>, row: Option<usize>) -> Option<ItemIx> {
        let Overlay::List(f) = &mut self.overlay else { return None };
        let hit = f.hit(vcx.core, row)?;
        self.overlay = Overlay::None;
        vcx.notify();
        match hit {
            // A hit removed meanwhile takes the player nowhere.
            Some(Found::Item(i)) => Some(i),
            Some(Found::Place(place)) if Some(&place) != vcx.core.place() => {
                vcx.request(ListRequest::Navigate { place, reselect: None });
                None
            }
            Some(Found::Place(_)) | None => None,
        }
    }

    /// The wheel over an open list scrolls it.
    pub(crate) fn panel_scroll(&mut self, vcx: &mut ViewMut<'_>, lines: f32) {
        if let Overlay::List(f) = &mut self.overlay {
            f.scroll(lines, &STYLE);
            vcx.notify();
        }
    }

    /// The panel's frame in the middle of the view, `rows` rows high below a title.
    fn panel_frame(&mut self, host: &dyn ViewHost, pt: &mut Painter, a: Rect, rows: usize, title: &str) -> Rect {
        pt.rect(a, 0.0, tf::SHADE_OVERLAY);
        let h = (rows as f32 + 2.0) * tf::LIST_ROW + 2.0 * tf::PLATE_PAD;
        let w = tf::LIST_W.min(a.width() - 32.0);
        let r = Rect::from_center_size(a.center(), v2(w, h));
        let (fill, text, _) = label_colors(host.settings(pt.cx));
        pt.rect(r, tf::PLATE_RADIUS * 2.0, fill);
        self.hud.panel = r;
        pt.text(v2(r.left() + 12.0, r.top() + tf::LIST_ROW * 0.6), Align::Left, title, Size::Map, text);
        r
    }

    /// The open list over `area`.
    pub(crate) fn paint_list(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, area: Rect) {
        if let Overlay::List(f) = &mut self.overlay {
            f.drop_stale(vcx.core);
        }
        let title = match &self.overlay {
            Overlay::List(f) if f.source() == Source::Items => t("fps.teleport_to_item"),
            Overlay::List(_) => t("fps.teleporters"),
            _ => return,
        };
        let r = self.panel_frame(vcx.host(), pt, area, tf::LIST_ROWS + 1, title);
        let Overlay::List(f) = &self.overlay else { return };
        let (_, text, dim) = label_colors(vcx.host().settings(pt.cx));
        let labels = (t("fps.type_to_filter"), t("fps.no_matches"));
        let rows = f.paint(&vcx.read(), pt, r, (text, dim), &STYLE, labels);
        self.hud.rows = rows;
    }

    /// The inventory panel over `area` with `pack`'s files.
    pub(crate) fn paint_inventory(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, area: Rect, pack: &Pack) {
        let n = pack.inventory.len();
        let shown = n.clamp(1, tf::LIST_ROWS - 2);
        let r = self.panel_frame(vcx.host(), pt, area, shown + 2, &tn!("fps.inventory_title", n, n));
        let (_, text, dim) = label_colors(vcx.host().settings(pt.cx));
        let mut y = r.top() + tf::LIST_ROW * 1.6;
        if n == 0 {
            pt.text(v2(r.center().x, y), Align::Center, t("fps.inventory_empty"), Size::Body, dim);
        }
        for file in pack.inventory.iter().take(shown) {
            let (line, _) = pt.name_line_in(&file.to_string(), Size::Body, text, r.width() - 24.0);
            pt.line(&line, r.left() + 12.0, y, Size::Body);
            y += tf::LIST_ROW;
        }
        if n > shown {
            pt.text(v2(r.left() + 12.0, y), Align::Left, &format!("+{}", n - shown), Size::Small, dim);
        }
        let mut rows = Vec::new();
        if n > 0 {
            let key = key_label(vcx.host().settings(pt.cx), Action::PickUp);
            let buttons = [
                (format!("{}  {key}", t("fps.drop_copy")), DROP_COPY),
                (format!("{}  Shift+{key}", t("fps.drop_move")), DROP_MOVE),
                (format!("{}  Del", t("fps.let_go")), LET_GO),
            ];
            let by = r.bottom() - tf::LIST_ROW;
            let bw = (r.width() - 24.0 - 2.0 * 8.0) / 3.0;
            for (k, (label, id)) in buttons.iter().enumerate() {
                let b = Rect::from_min_size(v2(r.left() + 12.0 + k as f32 * (bw + 8.0), by - 12.0), v2(bw, 24.0));
                pt.rect(b, tf::PLATE_RADIUS, mix(vcx.core.palette().accent, tf::PLATE_SOLID, 0.35));
                pt.text(b.center(), Align::Center, label, Size::Small, tf::WHITE);
                rows.push((b, *id));
            }
        }
        self.hud.rows = rows;
    }
}
