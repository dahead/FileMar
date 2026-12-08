//! The panels over the world: "Teleport to" (type part of a name, the matching items of the folder are listed and
//! Enter puts the player in front of the chosen one, in whichever wing it stands), the teleporters (favorite and
//! recent folders) and the inventory (the carried files, dropped here as a copy or a move, or let go). Up/Down,
//! Page Up/Down, Enter and a click choose, Esc closes; typing filters.

use super::hud::OwnHit;
use super::hud::{FpsHud, key_label};
use super::labels::label_colors;
use super::pack::Pack;
use super::{Fps, Overlay, Target};
use crate::model::{Action, Task};
use crate::theme as tf;
use filemar_core::keys::Key;
use filemar_fs::listing::ItemIx;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::t;
use filemar_i18n::tn;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::text::Painter;
use filemar_view::explore::keys::ActionSet;
use filemar_view::explore::panel::{LIST_STYLE, PanelHit, PanelHits};
use filemar_view::explore::plate::Plate;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_host::ViewHost;
use filemar_view::view_parts::{FinderHit, FinderInk, FinderKey, FinderTexts, Found, Source};
use gpui::{App, Keystroke, MouseButton};

impl Fps {
    /// Keys while a panel is open; returns whether they were taken (all but the window's Ctrl and Alt keys).
    pub(crate) fn panel_key(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke, cx: &mut App) -> bool {
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let key = Key::of(ks);
        let action = key.and_then(|key| super::PREFS.get(&vcx.host().settings(cx).views).keys.action(key));
        let close = key == Some(Key::Escape);
        match &mut self.screen.overlay {
            Overlay::None => return false,
            Overlay::Automap => {
                if close || action == Some(Action::Automap) {
                    self.screen.overlay = Overlay::None;
                }
            }
            Overlay::Inventory => {
                if close || action == Some(Action::Inventory) {
                    self.screen.overlay = Overlay::None;
                } else if action == Some(Action::PickUp) {
                    self.screen.overlay = Overlay::None;
                    let task = if m.shift { Task::Second } else { Task::Primary };
                    self.pack.drop(vcx, task.drop_mode(), &mut self.screen);
                } else if key == Some(Key::Delete) {
                    self.pack.empty(vcx, &mut self.screen);
                }
            }
            Overlay::List(f) => match f.key(ks, &vcx.read(), &LIST_STYLE, cx) {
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
        match self.screen.hud.panel.hit(p) {
            None if self.screen.hud.panel.in_frame(p) => {}
            None => self.screen.overlay = Overlay::None,
            Some(PanelHit::Drop(mode)) => self.pack.drop(vcx, mode, &mut self.screen),
            Some(PanelHit::LetGo) => self.pack.empty(vcx, &mut self.screen),
            Some(PanelHit::Row(row)) => {
                if button == MouseButton::Left
                    && let Some(item) = self.screen.choose(vcx, Some(row))
                {
                    self.teleport_to(vcx, item);
                }
            }
            // Doors are the automap's, which takes its clicks above.
            Some(PanelHit::Own(OwnHit::Door(_))) => {}
        }
        vcx.notify();
    }
}

impl FpsHud {
    /// Opens a panel over the world (the pointer goes free, the walking keys let go: `held`); the same panel again
    /// closes it.
    pub(crate) fn open(&mut self, vcx: &mut ViewMut<'_>, overlay: Overlay, held: &mut ActionSet<Action>, cx: &App) {
        // The next frame frees the pointer (a panel is used with it).
        held.clear();
        self.overlay = if self.overlay.closed_by(&overlay) { Overlay::None } else { overlay };
        self.refresh_list(vcx, cx);
        vcx.notify();
    }

    /// Fills the open list for its query.
    fn refresh_list(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        if let Overlay::List(f) = &mut self.overlay {
            f.fill(&vcx.read(), &LIST_STYLE, cx);
        }
    }

    /// Chooses the list's row `row` (`None`: the cursor's) and closes it: a place is gone to, an item is returned
    /// for the player to be put in front of it.
    fn choose(&mut self, vcx: &mut ViewMut<'_>, row: Option<usize>) -> Option<ItemIx> {
        let Overlay::List(f) = &mut self.overlay else { return None };
        let hit = f.hit(vcx.core, row);
        if matches!(hit, FinderHit::NoRow) {
            return None;
        }
        self.overlay = Overlay::None;
        vcx.notify();
        match hit {
            FinderHit::Found(Found::Item(i)) => Some(i),
            FinderHit::Found(Found::Place(place)) if Some(&place) != vcx.core.place() => {
                vcx.request(ListRequest::Navigate { place, reselect: None });
                None
            }
            // A hit removed meanwhile takes the player nowhere.
            FinderHit::Found(Found::Place(_)) | FinderHit::Gone | FinderHit::NoRow => None,
        }
    }

    /// The wheel over an open list scrolls it.
    pub(crate) fn panel_scroll(&mut self, vcx: &mut ViewMut<'_>, lines: f32) {
        if let Overlay::List(f) = &mut self.overlay {
            f.scroll(lines, &LIST_STYLE);
            vcx.notify();
        }
    }

    /// The panel's frame in the middle of the view, `rows` rows high below a title.
    fn panel_frame(&mut self, host: &dyn ViewHost, pt: &mut Painter, a: Rect, rows: usize, title: &str) -> Rect {
        let look = label_colors(host.settings(pt.cx));
        self.hud.panel.paint_frame(pt, a, (rows, tf::LIST_W), title, (look, tf::SHADE_OVERLAY))
    }

    /// The open list over `area`.
    pub(crate) fn paint_list(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, area: Rect) {
        if let Overlay::List(f) = &mut self.overlay {
            f.drop_stale(vcx.core);
        }
        let Overlay::List(f) = &self.overlay else { return };
        let title = match f.source() {
            Source::Items => t("fps.teleport_to_item"),
            Source::Places => t("fps.teleporters"),
        };
        let r = self.panel_frame(vcx.host(), pt, area, tf::LIST_ROWS + 1, title);
        let Overlay::List(f) = &self.overlay else { return };
        let Plate { text, dim, .. } = label_colors(vcx.host().settings(pt.cx));
        let texts = FinderTexts { type_to_filter: t("fps.type_to_filter"), no_matches: t("fps.no_matches") };
        let rows = f.paint(&vcx.read(), pt, r, FinderInk { text, dim }, &LIST_STYLE, texts);
        self.hud.panel.set_rows(rows);
    }

    /// The inventory panel over `area` with `pack`'s files.
    pub(crate) fn paint_inventory(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, area: Rect, pack: &Pack) {
        let n = pack.inventory.len();
        let rows = PanelHits::<OwnHit>::carried_rows(n) + 2;
        let r = self.panel_frame(vcx.host(), pt, area, rows, &tn!("fps.inventory_title", n, n));
        let look = label_colors(vcx.host().settings(pt.cx));
        let key = key_label(vcx.host().settings(pt.cx), Action::PickUp);
        let buttons = [
            (format!("{}  {key}", t("fps.drop_copy")), PanelHit::Drop(TransferMode::Copy)),
            (format!("{}  Shift+{key}", t("fps.drop_move")), PanelHit::Drop(TransferMode::Move)),
            (format!("{}  {}", t("fps.let_go"), Key::Delete.label()), PanelHit::LetGo),
        ];
        let files = (pack.inventory.files(), t("fps.inventory_empty"));
        self.hud.panel.paint_carried(pt, r, files, (look, vcx.core.palette().accent), &buttons);
    }
}
