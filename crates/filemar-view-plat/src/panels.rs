//! The panels over the level: "Warp to" (type part of a name, the matching items of the folder are listed and Enter
//! puts the character next to the chosen one, in whichever part it stands), fast travel (favorite and recent
//! folders) and the backpack (the carried files, dropped as a copy or a move, thrown into the trash, or let go).
//! Up/Down, Page Up/Down, Enter and a click choose, Esc closes; typing filters. The world map and the overview are
//! in `map`.

use super::act::Act;
use super::hud::OwnHit;
use super::hud::PlatHud;
use super::prefs::Prefs;
use super::{Overlay, Stage};
use crate::model::Action;
use crate::theme as tp;
use filemar_core::keys::Key;
use filemar_fs::path::ItemLocation;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::t;
use filemar_i18n::tn;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::text::Painter;
use filemar_view::explore::panel::{LIST_STYLE, PanelHit, PanelHits};
use filemar_view::explore::plate::Plate;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_parts::{FinderHit, FinderInk, FinderKey, FinderTexts, Found, Source};
use gpui::{App, Keystroke, MouseButton};

impl PlatHud {
    /// Fills the open list for its query.
    pub(crate) fn refresh_list(&mut self, vcx: &ViewMut<'_>, cx: &gpui::App) {
        if let Overlay::List(f) = &mut self.overlay {
            f.fill(&vcx.read(), &LIST_STYLE, cx);
        }
    }

    /// Keys while a panel is open: what they ask for (`None`: left to the window, its Ctrl and Alt keys).
    pub(crate) fn panel_key(&mut self, vcx: &ViewRead<'_>, ks: &Keystroke, prefs: &Prefs, cx: &App) -> Option<Act> {
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return None;
        }
        let key = Key::of(ks);
        let action = key.and_then(|key| prefs.own.keys.action(key));
        let close = key == Some(Key::Escape);
        let act = match &mut self.overlay {
            Overlay::None => return None,
            Overlay::Map | Overlay::Overview | Overlay::Keys => {
                let own = matches!(
                    (&self.overlay, action),
                    (Overlay::Map, Some(Action::Map))
                        | (Overlay::Overview, Some(Action::Overview))
                        | (Overlay::Keys, Some(Action::Help))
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
                    Act::Drop(super::keys::drop_mode(m))
                }
                Some(Action::Discard) => {
                    self.overlay = Overlay::None;
                    Act::Discard
                }
                _ if key == Some(Key::Delete) => Act::LetGo,
                _ => Act::None,
            },
            Overlay::List(f) => match f.key(ks, vcx, &LIST_STYLE, cx) {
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
        let hit = f.hit(vcx.core, row);
        if matches!(hit, FinderHit::NoRow) {
            return Act::None;
        }
        self.overlay = Overlay::None;
        self.moved_once = true;
        match hit {
            FinderHit::Found(Found::Item(i)) => Act::WarpTo(i),
            FinderHit::Found(Found::Place(p)) if Some(&p) != vcx.core.place() => Act::Navigate(p),
            // A hit removed meanwhile takes the player nowhere.
            FinderHit::Found(Found::Place(_)) | FinderHit::Gone | FinderHit::NoRow => Act::None,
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
        match (self.hits.panel.hit(p), &self.overlay) {
            (None, _) if self.hits.panel.in_frame(p) => Act::None,
            (None, _) => {
                self.overlay = Overlay::None;
                Act::None
            }
            (Some(PanelHit::Drop(mode)), _) => Act::Drop(mode),
            (Some(PanelHit::LetGo), _) => Act::LetGo,
            (Some(PanelHit::Own(OwnHit::ThrowAway)), _) => {
                self.overlay = Overlay::None;
                Act::Discard
            }
            (Some(PanelHit::Row(row)), Overlay::List(_)) if button == MouseButton::Left => self.choose(vcx, Some(row)),
            _ => Act::None,
        }
    }

    /// The wheel over an open list scrolls it; returns whether one is open.
    pub(crate) fn panel_scroll(&mut self, lines: f32) -> bool {
        let Overlay::List(f) = &mut self.overlay else { return false };
        f.scroll(lines, &LIST_STYLE);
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
            Overlay::Map => self.paint_map(a, vcx, pt, stage.prefs),
            Overlay::Overview => self.paint_overview(stage, vcx, pt),
            Overlay::Backpack => self.paint_backpack(a, carried, vcx, pt, stage.prefs),
            Overlay::Keys => self.paint_keys(a, pt, stage.prefs),
            Overlay::List(_) => self.paint_list(a, vcx, pt, stage.prefs),
            Overlay::None => {}
        }
    }

    /// The panel's frame in the middle of `a`, `rows` rows high below a title.
    pub(crate) fn panel_frame(
        &mut self,
        a: Rect,
        prefs: &Prefs,
        pt: &mut Painter,
        (rows, title): (usize, &str),
        width: f32,
    ) -> Rect {
        let look = prefs.plate;
        let look = Plate { fill: gpui::Rgba { a: look.fill.a.max(0.94), ..look.fill }, ..look };
        self.hits.panel.paint_frame(pt, a, (rows, width), title, (look, tp::SHADE))
    }

    fn paint_list(&mut self, a: Rect, vcx: &ViewRead<'_>, pt: &mut Painter, prefs: &Prefs) {
        if let Overlay::List(f) = &mut self.overlay {
            f.drop_stale(vcx.core);
        }
        let title = match &self.overlay {
            Overlay::List(f) if f.source() == Source::Items => t("plat.warp_to"),
            Overlay::List(_) => t("plat.fast_travel"),
            _ => return,
        };
        let r = self.panel_frame(a, prefs, pt, (tp::LIST_ROWS + 1, title), tp::LIST_W);
        let Overlay::List(f) = &self.overlay else { return };
        let Plate { text, dim, .. } = prefs.plate;
        let texts = FinderTexts { type_to_filter: t("plat.type_to_filter"), no_matches: t("plat.no_matches") };
        let rows = f.paint(vcx, pt, r, FinderInk { text, dim }, &LIST_STYLE, texts);
        self.hits.panel.set_rows(rows);
    }

    fn paint_backpack(
        &mut self,
        a: Rect,
        carried: &[ItemLocation],
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        prefs: &Prefs,
    ) {
        let n = carried.len();
        let rows = PanelHits::<OwnHit>::carried_rows(n) + 2;
        let r = self.panel_frame(a, prefs, pt, (rows, &tn!("plat.backpack_title", n, n)), tp::LIST_W);
        let look = prefs.plate;
        let key = |a| prefs.key_label(a);
        let drop = key(Action::Drop);
        let buttons = [
            (format!("{}  {drop}", t("plat.drop_copy")), PanelHit::Drop(TransferMode::Copy)),
            (format!("{}  Shift+{drop}", t("plat.drop_move")), PanelHit::Drop(TransferMode::Move)),
            (format!("{}  {}", t("plat.throw_away"), key(Action::Discard)), PanelHit::Own(OwnHit::ThrowAway)),
            (format!("{}  {}", t("plat.let_go"), Key::Delete.label()), PanelHit::LetGo),
        ];
        let files = (carried, t("plat.backpack_empty"));
        self.hits.panel.paint_carried(pt, r, files, (look, vcx.core.palette().accent), &buttons);
    }
}
