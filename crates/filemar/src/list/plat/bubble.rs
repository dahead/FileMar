//! The info bubble over the highlighted target: the file the character stands at (name, type, size, date modified
//! and its keys), else the house in front (name, entry count, date and its keys), else a way at either end. When
//! a file stands in front of a house, the bubble names both with their own key – E for the file, ↑ for the house –
//! so the two targets cannot be mistaken; the house's whole name shows here, larger than over its roof.

use super::super::FileList;
use super::super::text::{Painter, Size};
use super::hud::key_label;
use super::labels::plate;
use super::render::Pic;
use crate::theme::plat as tp;
use filemar_core::i18n::t;
use filemar_core::plat::level::{GROUND, TERRACE, TILE_PX, WAY_REACH, WAY_UP_X};
use filemar_core::plat::settings::Action;
use filemar_core::{tf, tn};

const T: f32 = TILE_PX as f32;
/// The Up arrow, which always enters (besides the bound key).
const UP: &str = "↑";

impl FileList {
    /// Type, size or entry count, and date of item `item`, joined by dots.
    fn plat_detail(&self, item: u32) -> String {
        let it = self.core.listing.item(item as usize);
        let mut detail = String::new();
        super::super::details::type_fallback(self.core.listing.ext(item as usize), it.is_dir(), &mut detail);
        let mut more = String::new();
        if it.is_dir() {
            match self.plat_count(item) {
                Some(n) => more = tn!("common.items", n as usize, n),
                None if self.plat_counting() => more.push('…'),
                None => {}
            }
        } else {
            super::super::format::size_human(it.size, &mut more);
        }
        for part in [more, self.plat_date(it.modified)] {
            if !part.is_empty() {
                detail.push_str("  ·  ");
                detail.push_str(&part);
            }
        }
        detail
    }

    fn plat_date(&self, t: i64) -> String {
        let mut date = String::new();
        super::super::format::date(t, &mut date);
        date
    }

    pub(super) fn plat_paint_bubble(&mut self, pt: &mut Painter) {
        if !matches!(self.views.plat.overlay, super::Overlay::None) || self.views.plat.transition.is_some() {
            return;
        }
        let (fill, text, dim) = self.plat_label_colors(pt.cx);
        let k = |a| key_label(pt.cx, a);
        let b = self.views.plat.body;
        let on_ground = b.grounded && b.y >= GROUND - 0.01;
        let house = self.views.plat.house.and_then(|h| self.views.plat.level.houses.get(h)).copied();
        // The house behind a file: its key and whole name on a line of its own.
        let mut behind = String::new();
        let (title, detail, hint, top) = if let Some(o) =
            self.views.plat.at.and_then(|k| self.views.plat.level.objects.get(k))
        {
            let archive = crate::archive::is_archive_name(self.core.listing.name(o.item as usize));
            let hint = match self.plat_pic(o.item) {
                _ if o.count > 1 => tf!("plat.stack_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
                Pic::Critter(_) => tf!("plat.critter_hint", k(Action::Tag)),
                _ if archive => tf!("plat.archive_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
                _ => tf!("plat.file_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
            };
            if let Some(h) = house {
                behind = tf!("plat.house_behind", UP, self.display_name(h.item as usize));
            }
            let top = super::render::pic_height(self.plat_pic(o.item));
            let name = self.display_name(o.item as usize).to_owned();
            let mut detail = self.plat_detail(o.item);
            if o.count > 1 {
                let mut total = String::new();
                super::super::format::size_human(self.plat_stack_bytes(o.item), &mut total);
                detail = tn!("plat.stack_detail", o.count as usize, o.count, total);
            }
            (name, detail, hint, self.plat_to_screen(o.x * T, o.y * T - top - 4.0))
        } else if let Some(h) = house {
            let hint = match self.plat_pic(h.item) {
                Pic::Gate => t("plat.gate_hint").to_owned(),
                _ if !self.views.plat.backpack.is_empty() => {
                    tf!("plat.house_hint_drop", UP, k(Action::Drop), k(Action::Tag))
                }
                _ => tf!("plat.house_hint", UP, k(Action::Tag), k(Action::PickUp)),
            };
            let top = GROUND - TERRACE - filemar_core::plat::house::height(self.plat_count(h.item));
            let name = self.display_name(h.item as usize).to_owned();
            (name, self.plat_detail(h.item), hint, self.plat_to_screen(h.x * T, top * T - 4.0))
        } else if on_ground && (b.x - WAY_UP_X).abs() < WAY_REACH {
            let title = if self.views.plat.part > 0 {
                tf!("plat.back_to_part", self.views.plat.part)
            } else {
                tf!("plat.up_to", self.plat_parent_name())
            };
            let at = self.plat_to_screen(WAY_UP_X * T, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (title, String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else if let Some(on) =
            self.plat_way_on_text().filter(|_| on_ground && (b.x - self.views.plat.level.way_on_x()).abs() < WAY_REACH)
        {
            let x = self.views.plat.level.way_on_x() * T;
            let at = self.plat_to_screen(x, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (tf!("plat.on_to", on), String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else {
            return;
        };
        let a = self.views.plat.area;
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
