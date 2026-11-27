//! The info bubble over the highlighted target: the file the character stands at (name, type, size, date modified
//! and its keys), else the house in front (name, entry count, date and its keys), else a way at either end. When
//! a file stands in front of a house, the bubble names both with their own key – E for the file, ↑ for the house –
//! so the two targets cannot be mistaken; the house's whole name shows here, larger than over its roof.

use super::super::text::{Painter, Size};
use super::Plat;
use super::hud::key_label;
use super::labels::plate;
use super::render::Pic;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::plat as tp;
use filemar_core::i18n::t;
use filemar_core::plat::level::{GROUND, TERRACE, TILE_PX, WAY_REACH, WAY_UP_X};
use filemar_core::plat::settings::Action;
use filemar_core::{tf, tn};

const T: f32 = TILE_PX as f32;
/// The Up arrow, which always enters (besides the bound key).
const UP: &str = "↑";

impl Plat {
    /// Type, size or entry count, and date of item `item`, joined by dots.
    fn detail(&self, vcx: &ViewRead<'_>, item: u32) -> String {
        let it = vcx.core.listing.item(item as usize);
        let mut detail = String::new();
        super::super::details::type_fallback(vcx.core.listing.ext(item as usize), it.is_dir(), &mut detail);
        let mut more = String::new();
        if it.is_dir() {
            match self.count(vcx, item) {
                Some(n) => more = tn!("common.items", n as usize, n),
                None if self.counting() => more.push('…'),
                None => {}
            }
        } else {
            super::super::format::size_human(it.size, &mut more);
        }
        for part in [more, self.date(it.modified)] {
            if !part.is_empty() {
                detail.push_str("  ·  ");
                detail.push_str(&part);
            }
        }
        detail
    }

    fn date(&self, t: i64) -> String {
        let mut date = String::new();
        super::super::format::date(t, &mut date);
        date
    }

    pub(super) fn paint_bubble(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter) {
        if !matches!(self.overlay, super::Overlay::None) || self.transition.is_some() {
            return;
        }
        let (fill, text, dim) = self.label_colors(pt.cx);
        let k = |a| key_label(pt.cx, a);
        let b = self.body;
        let on_ground = b.grounded && b.y >= GROUND - 0.01;
        let house = self.house.and_then(|h| self.level.houses.get(h)).copied();
        // The house behind a file: its key and whole name on a line of its own.
        let mut behind = String::new();
        let (title, detail, hint, top) = if let Some(o) = self.at.and_then(|k| self.level.objects.get(k)) {
            let archive = crate::archive::is_archive_name(vcx.core.listing.name(o.item as usize));
            let hint = match self.pic(&vcx.read(), o.item) {
                _ if o.count > 1 => tf!("plat.stack_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
                Pic::Critter(_) => tf!("plat.critter_hint", k(Action::Tag)),
                _ if archive => tf!("plat.archive_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
                _ => tf!("plat.file_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
            };
            if let Some(h) = house {
                behind = tf!("plat.house_behind", UP, vcx.display_name(h.item as usize));
            }
            let top = super::render::pic_height(self.pic(&vcx.read(), o.item));
            let name = vcx.display_name(o.item as usize).to_owned();
            let mut detail = self.detail(&vcx.read(), o.item);
            if o.count > 1 {
                let mut total = String::new();
                super::super::format::size_human(self.stack_bytes(&vcx.read(), o.item), &mut total);
                detail = tn!("plat.stack_detail", o.count as usize, o.count, total);
            }
            (name, detail, hint, self.to_screen(o.x * T, o.y * T - top - 4.0))
        } else if let Some(h) = house {
            let hint = match self.pic(&vcx.read(), h.item) {
                Pic::Gate => t("plat.gate_hint").to_owned(),
                _ if !self.backpack.is_empty() => {
                    tf!("plat.house_hint_drop", UP, k(Action::Drop), k(Action::Tag))
                }
                _ => tf!("plat.house_hint", UP, k(Action::Tag), k(Action::PickUp)),
            };
            let top = GROUND - TERRACE - filemar_core::plat::house::height(self.count(&vcx.read(), h.item));
            let name = vcx.display_name(h.item as usize).to_owned();
            (name, self.detail(&vcx.read(), h.item), hint, self.to_screen(h.x * T, top * T - 4.0))
        } else if on_ground && (b.x - WAY_UP_X).abs() < WAY_REACH {
            let title = if self.part > 0 {
                tf!("plat.back_to_part", self.part)
            } else {
                tf!("plat.up_to", self.parent_name(&vcx.read()))
            };
            let at = self.to_screen(WAY_UP_X * T, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (title, String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else if let Some(on) =
            self.way_on_text(&vcx.read()).filter(|_| on_ground && (b.x - self.level.way_on_x()).abs() < WAY_REACH)
        {
            let x = self.level.way_on_x() * T;
            let at = self.to_screen(x, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (tf!("plat.on_to", on), String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else {
            return;
        };
        let a = self.area;
        let half = tp::BUBBLE_W.min(a.width() - 16.0) / 2.0;
        let x = top.x.clamp(a.left() + half + 8.0, (a.right() - half - 8.0).max(a.left() + half + 8.0));
        let y = top.y.max(a.top() + tp::HUD_HEIGHT + 110.0);
        let mut lines = vec![(title.as_str(), Size::Map, text)];
        if !detail.is_empty() {
            lines.push((detail.as_str(), Size::Body, dim));
        }
        lines.push((hint.as_str(), Size::Small, dim));
        if !behind.is_empty() {
            lines.push((behind.as_str(), Size::Body, text));
        }
        plate(pt, super::super::geom::v2(x, y), &lines, fill, true, 2.0 * half - 2.0 * tp::PLATE_PAD);
    }
}
