//! The panels over the level: "Warp to" (type part of a name, the matching items of the folder are listed and Enter
//! puts the character next to the chosen one, in whichever part it stands), fast travel (favorite and recent
//! folders) and the backpack (the carried files, dropped as a copy or a move, thrown into the trash, or let go).
//! Up/Down, Page Up/Down, Enter and a click choose, Esc closes; typing filters. The world map and the overview are
//! in `map`.

use super::act::Act;
use super::hud::{PlatHud, key_label};
use super::labels::label_colors;
use super::{Overlay, Stage};
use crate::model::Action;
use crate::theme as tp;
use filemar_core::keys::Key;
use filemar_fs::path::ItemLocation;
use filemar_i18n::t;
use filemar_i18n::tn;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::mix;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::ViewHost;
use filemar_view::view_parts::{FinderKey, FinderStyle, Found, Source};
use gpui::{App, Keystroke, MouseButton};

/// The look of the list panel's rows.
const STYLE: FinderStyle = FinderStyle {
    row: tp::LIST_ROW,
    rows: tp::LIST_ROWS,
    max: tp::FIND_MAX,
    radius: tp::PLATE_RADIUS,
    solid: tp::PLATE_SOLID,
};

/// Backpack buttons in the hit list: empty here as a copy, as a move, let go.
const THROW_AWAY: usize = usize::MAX - 3;
const DROP_COPY: usize = usize::MAX - 2;
const DROP_MOVE: usize = usize::MAX - 1;
const LET_GO: usize = usize::MAX;

impl PlatHud {
    /// Fills the open list for its query.
    pub(crate) fn refresh_list(&mut self, vcx: &ViewMut<'_>, cx: &gpui::App) {
        if let Overlay::List(f) = &mut self.overlay {
            f.fill(&vcx.read(), &STYLE, cx);
        }
    }

    /// Keys while a panel is open: what they ask for (`None`: left to the window, its Ctrl and Alt keys).
    pub(crate) fn panel_key(&mut self, vcx: &ViewRead<'_>, ks: &Keystroke, cx: &App) -> Option<Act> {
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return None;
        }
        let action = super::PREFS.get(&vcx.host().settings(cx).views).keys.action(&ks.key);
        let key = Key::of(ks);
        let close = key == Some(Key::Escape);
        let act = match &mut self.overlay {
            Overlay::None => return None,
            Overlay::Map | Overlay::Overview => {
                let own = matches!(
                    (&self.overlay, action),
                    (Overlay::Map, Some(Action::Map)) | (Overlay::Overview, Some(Action::Overview))
                );
                if close || own {
                    self.overlay = Overlay::None;
                }
                Act::None
            }
            Overlay::Backpack => match action {
                _ if close => {
                    self.overlay = Overlay::None;
                    Act::None
                }
                Some(Action::Backpack) => {
                    self.overlay = Overlay::None;
                    Act::None
                }
                Some(Action::PickUp | Action::Drop) => {
                    self.overlay = Overlay::None;
                    Act::Drop { moving: m.shift }
                }
                Some(Action::Discard) => {
                    self.overlay = Overlay::None;
                    Act::Discard
                }
                _ if key == Some(Key::Delete) => Act::LetGo,
                _ => Act::None,
            },
            Overlay::List(f) => match f.key(ks, vcx, &STYLE, cx) {
                FinderKey::Close => {
                    self.overlay = Overlay::None;
                    Act::None
                }
                FinderKey::Choose => self.choose(vcx, None),
                FinderKey::Changed | FinderKey::Ignored => Act::None,
            },
        };
        Some(act)
    }

    /// Chooses the list's row `row` (`None`: the cursor's).
    fn choose(&mut self, vcx: &ViewRead<'_>, row: Option<usize>) -> Act {
        let Overlay::List(f) = &mut self.overlay else { return Act::None };
        let Some(hit) = f.hit(vcx.core, row) else { return Act::None };
        self.overlay = Overlay::None;
        self.moved_once = true;
        match hit {
            // A hit removed meanwhile takes the player nowhere.
            Some(Found::Item(i)) => Act::WarpTo(i),
            Some(Found::Place(p)) if Some(&p) != vcx.core.place() => Act::Navigate(p),
            Some(Found::Place(_)) | None => Act::None,
        }
    }

    /// A click while a panel is open: on a row or button it acts, outside the panel it closes it (`current`: the
    /// level is built for the items shown now).
    pub(crate) fn panel_click(&mut self, vcx: &ViewRead<'_>, p: V2, button: MouseButton, current: bool) -> Act {
        match self.overlay {
            Overlay::Map => return self.map_click(vcx, p),
            Overlay::Overview => return self.overview_click(p, current),
            _ => {}
        }
        let hit = self.hits.rows.iter().find(|(r, _)| r.contains(p)).map(|&(_, i)| i);
        match (hit, &self.overlay) {
            (None, _) if self.hits.panel.contains(p) => Act::None,
            (None, _) => {
                self.overlay = Overlay::None;
                Act::None
            }
            (Some(DROP_COPY), _) => Act::Drop { moving: false },
            (Some(DROP_MOVE), _) => Act::Drop { moving: true },
            (Some(LET_GO), _) => Act::LetGo,
            (Some(THROW_AWAY), _) => {
                self.overlay = Overlay::None;
                Act::Discard
            }
            (Some(row), Overlay::List(_)) if button == MouseButton::Left => self.choose(vcx, Some(row)),
            _ => Act::None,
        }
    }

    /// The wheel over an open list scrolls it; returns whether one is open.
    pub(crate) fn panel_scroll(&mut self, lines: f32) -> bool {
        let Overlay::List(f) = &mut self.overlay else { return false };
        f.scroll(lines, &STYLE);
        true
    }

    /// The open panel, the world map or the overview over the level of `stage` (`carried`: the backpack's files).
    pub(crate) fn paint_overlay(
        &mut self,
        stage: &Stage<'_>,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        carried: &[ItemLocation],
    ) {
        let a = stage.paint.area;
        match &self.overlay {
            Overlay::Map => self.paint_map(a, vcx, pt),
            Overlay::Overview => self.paint_overview(stage, vcx, pt),
            Overlay::Backpack => self.paint_backpack(a, carried, vcx, pt),
            Overlay::List(_) => self.paint_list(a, vcx, pt),
            Overlay::None => {}
        }
    }

    /// The panel's frame in the middle of `a`, `rows` rows high below a title.
    pub(crate) fn panel_frame(
        &mut self,
        a: Rect,
        host: &dyn ViewHost,
        pt: &mut Painter,
        (rows, title): (usize, &str),
        width: f32,
    ) -> Rect {
        pt.rect(a, 0.0, tp::SHADE);
        let h = ((rows as f32 + 2.0) * tp::LIST_ROW + 2.0 * tp::PLATE_PAD).min(a.height() - 16.0);
        let w = width.min(a.width() - 32.0);
        let r = Rect::from_center_size(a.center(), v2(w, h));
        let (fill, text, _) = label_colors(host.settings(pt.cx));
        pt.rect(r, tp::PLATE_RADIUS * 2.0, gpui::Rgba { a: fill.a.max(0.94), ..fill });
        self.hits.panel = r;
        pt.text(v2(r.left() + 12.0, r.top() + tp::LIST_ROW * 0.6), Align::Left, title, Size::Map, text);
        r
    }

    fn paint_list(&mut self, a: Rect, vcx: &ViewRead<'_>, pt: &mut Painter) {
        if let Overlay::List(f) = &mut self.overlay {
            f.drop_stale(vcx.core);
        }
        let title = match &self.overlay {
            Overlay::List(f) if f.source() == Source::Items => t("plat.warp_to"),
            Overlay::List(_) => t("plat.fast_travel"),
            _ => return,
        };
        let r = self.panel_frame(a, vcx.host(), pt, (tp::LIST_ROWS + 1, title), tp::LIST_W);
        let Overlay::List(f) = &self.overlay else { return };
        let (_, text, dim) = label_colors(vcx.host().settings(pt.cx));
        let labels = (t("plat.type_to_filter"), t("plat.no_matches"));
        let rows = f.paint(vcx, pt, r, (text, dim), &STYLE, labels);
        self.hits.rows = rows;
    }

    fn paint_backpack(&mut self, a: Rect, carried: &[ItemLocation], vcx: &ViewRead<'_>, pt: &mut Painter) {
        let n = carried.len();
        let shown = n.clamp(1, tp::LIST_ROWS - 2);
        let r = self.panel_frame(a, vcx.host(), pt, (shown + 2, &tn!("plat.backpack_title", n, n)), tp::LIST_W);
        let (_, text, dim) = label_colors(vcx.host().settings(pt.cx));
        let mut y = r.top() + tp::LIST_ROW * 1.6;
        if n == 0 {
            pt.text(v2(r.center().x, y), Align::Center, t("plat.backpack_empty"), Size::Body, dim);
        }
        for file in carried.iter().take(shown) {
            let (line, _) = pt.name_line_in(&file.to_string(), Size::Body, text, r.width() - 24.0);
            pt.line(&line, r.left() + 12.0, y, Size::Body);
            y += tp::LIST_ROW;
        }
        if n > shown {
            pt.text(v2(r.left() + 12.0, y), Align::Left, &format!("+{}", n - shown), Size::Small, dim);
        }
        let mut rows = Vec::new();
        if n > 0 {
            let key = key_label(vcx.host().settings(pt.cx), Action::Drop);
            let buttons = [
                (format!("{}  {key}", t("plat.drop_copy")), DROP_COPY),
                (format!("{}  Shift+{key}", t("plat.drop_move")), DROP_MOVE),
                (
                    format!("{}  {}", t("plat.throw_away"), key_label(vcx.host().settings(pt.cx), Action::Discard)),
                    THROW_AWAY,
                ),
                (format!("{}  Del", t("plat.let_go")), LET_GO),
            ];
            let by = r.bottom() - tp::LIST_ROW;
            let bw = (r.width() - 24.0 - 3.0 * 8.0) / buttons.len() as f32;
            for (k, (label, id)) in buttons.iter().enumerate() {
                let b = Rect::from_min_size(v2(r.left() + 12.0 + k as f32 * (bw + 8.0), by - 12.0), v2(bw, 24.0));
                pt.rect(b, tp::PLATE_RADIUS, mix(vcx.core.palette().accent, tp::PLATE_SOLID, 0.35));
                pt.text(b.center(), Align::Center, label, Size::Small, tp::WHITE);
                rows.push((b, *id));
            }
        }
        self.hits.rows = rows;
    }
}
