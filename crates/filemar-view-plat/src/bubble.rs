//! The info bubble over the highlighted target: the file the character stands at (name, type, size, date modified
//! and its keys), else the house in front (name, entry count, date and its keys), else a way at either end. When
//! a file stands in front of a house, the bubble names both with their own key – E for the file, ↑ for the house –
//! so the two targets cannot be mistaken; the house's whole name shows here, larger than over its roof.

use super::Stage;
use super::hud::key_label;
use super::labels::{label_colors, parent_name};
use crate::model::{Action, Exhibit, FileProblem, HouseKind};
use crate::model::{GROUND, TERRACE, TILE_PX, WAY_REACH, WAY_UP_X};
use crate::theme as tp;
use filemar_fs::listing::ItemIx;
use filemar_fs::time::Timestamp;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::text::{Painter, Size};
use filemar_view::explore::plate::{Plate, PlateLine, PlateSide, paint_plate};
use filemar_view::view_cx::ViewRead;

const T: f32 = TILE_PX as f32;
/// The Up arrow, which always enters (besides the bound key).
const UP: &str = "↑";

impl Stage<'_> {
    /// Type, size or entry count, and date of item `item`, joined by dots.
    fn detail(&self, vcx: &ViewRead<'_>, item: ItemIx) -> String {
        let it = vcx.core.listing().item(item);
        let mut detail = String::new();
        filemar_view::rows::type_fallback(&vcx.core.listing().file_type(item), &mut detail);
        let mut more = String::new();
        if it.is_dir() {
            match self.watch.count(vcx, item) {
                Some(n) => more = tn!("common.items", n as usize, n),
                None if self.watch.counting() => more.push('…'),
                None => {}
            }
        } else {
            filemar_ui_base::format::size_human(it.size, &mut more);
        }
        for part in [more, date(it.modified)] {
            if !part.is_empty() {
                detail.push_str("  ·  ");
                detail.push_str(&part);
            }
        }
        detail
    }

    /// The bubble over the highlighted target (`carrying`: the backpack holds files).
    pub(super) fn paint_bubble(&self, vcx: &ViewRead<'_>, pt: &mut Painter, carrying: bool) {
        let Plate { fill, text, dim } = label_colors(vcx.host().settings(pt.cx));
        let k = |a| key_label(vcx.host().settings(pt.cx), a);
        let b = self.player.body;
        let on_ground = b.grounded() && b.y() >= GROUND - 0.01;
        let house = self.course.house.and_then(|h| self.course.level.houses.get(h)).copied();
        // The house behind a file: its key and whole name on a line of its own.
        let mut behind = String::new();
        let (title, detail, hint, top) = if let Some(o) = self.course.at.and_then(|k| self.course.level.objects.get(k))
        {
            let archive = matches!(vcx.item_place(o.item), Some(filemar_fs::path::Place::Archive(_)));
            let exhibit = self.exhibit(vcx, o.item);
            let hint = match exhibit {
                _ if o.count > 1 => tf!("plat.stack_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
                Exhibit::Problem(FileProblem::EmptyFile | FileProblem::BrokenLink | FileProblem::Duplicate) => {
                    tf!("plat.critter_hint", k(Action::Tag))
                }
                Exhibit::File(_) | Exhibit::House(_) if archive => {
                    tf!("plat.archive_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp))
                }
                Exhibit::File(_) | Exhibit::House(_) => {
                    tf!("plat.file_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp))
                }
            };
            if let Some(h) = house {
                behind = tf!("plat.house_behind", UP, vcx.display_name(h.item));
            }
            let top = exhibit.height();
            let name = vcx.display_name(o.item).to_owned();
            let mut detail = self.detail(vcx, o.item);
            if o.count > 1 {
                let mut total = String::new();
                filemar_ui_base::format::size_human(self.exhibits.stack_bytes(vcx, o.item), &mut total);
                detail = tn!("plat.stack_detail", o.count as usize, o.count, total);
            }
            (name, detail, hint, self.screen_at(o.x * T, o.y * T - top - 4.0))
        } else if let Some(h) = house {
            let hint = match self.house_kind(vcx, h.item) {
                HouseKind::Gate => t("plat.gate_hint").to_owned(),
                HouseKind::Door | HouseKind::Portal | HouseKind::Loop if carrying => {
                    tf!("plat.house_hint_drop", UP, k(Action::Drop), k(Action::Tag))
                }
                HouseKind::Door | HouseKind::Portal | HouseKind::Loop => {
                    tf!("plat.house_hint", UP, k(Action::Tag), k(Action::PickUp))
                }
            };
            let top = GROUND - TERRACE - crate::model::house_height(self.watch.count(vcx, h.item));
            let name = vcx.display_name(h.item).to_owned();
            (name, self.detail(vcx, h.item), hint, self.screen_at(h.x * T, top * T - 4.0))
        } else if on_ground && (b.x() - WAY_UP_X).abs() < WAY_REACH {
            let title = if self.course.part > 0 {
                tf!("plat.back_to_part", self.course.part)
            } else {
                tf!("plat.up_to", parent_name(vcx))
            };
            let at = self.screen_at(WAY_UP_X * T, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (title, String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else if let Some(on) =
            self.way_on_text(vcx).filter(|_| on_ground && (b.x() - self.course.level.way_on_x()).abs() < WAY_REACH)
        {
            let x = self.course.level.way_on_x() * T;
            let at = self.screen_at(x, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (tf!("plat.on_to", on), String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else {
            return;
        };
        let a = self.paint.area;
        let half = tp::BUBBLE_W.min(a.width() - 16.0) / 2.0;
        let x = top.x.clamp(a.left() + half + 8.0, (a.right() - half - 8.0).max(a.left() + half + 8.0));
        let y = top.y.max(a.top() + tp::HUD_HEIGHT + 110.0);
        let mut lines = vec![PlateLine::new(title.as_str(), Size::Map, text)];
        if !detail.is_empty() {
            lines.push(PlateLine::new(detail.as_str(), Size::Body, dim));
        }
        lines.push(PlateLine::new(hint.as_str(), Size::Small, dim));
        if !behind.is_empty() {
            lines.push(PlateLine::new(behind.as_str(), Size::Body, text));
        }
        paint_plate(
            pt,
            filemar_ui_base::geom::v2(x, y),
            &lines,
            fill,
            PlateSide::Above,
            2.0 * half - 2.0 * tp::PLATE_PAD,
        );
    }
}

/// Date `t` as shown.
fn date(t: Option<Timestamp>) -> String {
    let mut date = String::new();
    filemar_ui_base::format::date(t, &mut date);
    date
}
