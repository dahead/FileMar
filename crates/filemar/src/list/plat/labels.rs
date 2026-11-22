//! The crisp text over the level, at the screen's own resolution: names over the objects (doors with their entry
//! count), the signposts' groups on their boards, the signs of the ways at both ends, notes for a folder still
//! loading, unreadable or empty, and the info bubble of what the character stands at (name, type, size, date
//! modified and the keys that work on it). Text sits on a plate so it reads on any background.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size};
use super::hud::key_label;
use super::render::Pic;
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_core::i18n::t;
use filemar_core::listing::group::SIZE_GROUPS;
use filemar_core::plat::level::{GROUND, TILE_PX, WAY_REACH, WAY_UP_X};
use filemar_core::plat::settings::Action;
use filemar_core::plat::sign::Sign;
use filemar_core::{tf, tn};
use gpui::Rgba;

const T: f32 = TILE_PX as f32;

/// Text on a plate centered on `at` across, its bottom (`above`) or top edge on it, lines at most `max` wide;
/// returns the plate.
pub(super) fn plate(pt: &mut Painter, at: V2, lines: &[(&str, Size, Rgba)], fill: Rgba, above: bool, max: f32) -> Rect {
    let mut shaped = Vec::with_capacity(lines.len());
    let (mut w, mut h) = (0.0f32, 0.0f32);
    for &(text, size, color) in lines {
        let (line, _) = pt.name_line_in(text, size, color, max);
        w = w.max(f32::from(line.width()));
        let lh = pt.line_height(size);
        h += lh;
        shaped.push((line, size, lh));
    }
    let size = v2(w + 2.0 * tp::PLATE_PAD, h + tp::PLATE_PAD);
    let top = if above { at.y - size.y } else { at.y };
    let r = Rect::from_min_size(v2(at.x - size.x / 2.0, top), size);
    pt.rect(r, tp::PLATE_RADIUS, fill);
    let mut y = r.top() + tp::PLATE_PAD / 2.0;
    for (line, size, lh) in shaped {
        let x = r.center().x - f32::from(line.width()) / 2.0;
        pt.line(&line, x, y + lh / 2.0, size);
        y += lh;
    }
    r
}

impl FileList {
    /// The plate color and the text colors (bright, dim) of labels.
    pub(super) fn plat_label_colors(&self, cx: &gpui::App) -> (Rgba, Rgba, Rgba) {
        if Shared::get(cx).settings.plat.high_contrast {
            (tp::PLATE_SOLID, tp::WHITE, tp::WHITE)
        } else {
            (tp::PLATE, tp::PLATE_TEXT, tp::PLATE_DIM)
        }
    }

    /// What a signpost of group `sign` says.
    pub(super) fn plat_sign_text(&self, sign: Sign) -> String {
        match sign {
            Sign::None => String::new(),
            Sign::Folders => t("common.folders").to_owned(),
            Sign::Letter(c) => c.to_string(),
            Sign::Digits => "0–9".to_owned(),
            Sign::Symbols => "#".to_owned(),
            Sign::Year(y) => y.to_string(),
            Sign::NoDate => t("plat.sign_no_date").to_owned(),
            Sign::Ext(0) => t("plat.sign_no_extension").to_owned(),
            Sign::Ext(id) => format!(".{}", self.listing.extensions().name(id).to_uppercase()),
            Sign::Size(g) => t(SIZE_GROUPS[(g as usize).min(SIZE_GROUPS.len() - 1)].1).to_owned(),
        }
    }

    /// The parent folder's name, for the way up.
    fn plat_parent_name(&self) -> String {
        let parent = filemar_core::virtual_folder::parent(&self.folder, true);
        parent.as_deref().map(|p| self.plat_folder_name(p)).unwrap_or_default()
    }

    /// What the way on at the right end leads to (`None`: nowhere).
    fn plat_way_on_text(&self) -> Option<String> {
        let (part, parts) = (self.plat.part, self.plat_parts());
        if part + 1 < parts {
            return Some(tf!("plat.part_of", part + 2, parts));
        }
        self.plat_next_folder().map(|p| self.plat_folder_name(&p))
    }

    pub(super) fn plat_paint_labels(&mut self, pt: &mut Painter) {
        let (fill, text, dim) = self.plat_label_colors(pt.cx);
        let a = self.plat.area;
        let (cam_x, w) = (self.plat.cam.map_or(0.0, |c| c.0), self.plat.canvas.w as f32);
        let visible = |x: f32| x + 4.0 * T >= cam_x && x - 4.0 * T <= cam_x + w;
        let slot = 3.0 * T * self.plat.px - 6.0;
        let ground = GROUND * T;
        // The ways at both ends.
        let up = if self.plat.part > 0 {
            tf!("plat.part_of", self.plat.part, self.plat_parts())
        } else {
            let name = self.plat_parent_name();
            if name.is_empty() { t("plat.top_level_short").to_owned() } else { name }
        };
        let at = self.plat_to_screen(WAY_UP_X * T, ground - super::art::DOOR_H as f32 - 3.0);
        let arrow = if self.plat.part > 0 { "←" } else { "↑" };
        plate(pt, at, &[(&format!("{arrow} {up}"), Size::Body, tp::WAY_UP)], fill, true, tp::LABEL_MAX);
        if let Some(on) = self.plat_way_on_text() {
            let x = self.plat.level.way_on_x() * T;
            let at = self.plat_to_screen(x, ground - super::art::DOOR_H as f32 - 3.0);
            plate(pt, at, &[(&format!("{on} →"), Size::Body, tp::WAY_ON)], fill, true, tp::LABEL_MAX);
        }
        for p in &self.plat.level.posts {
            if !visible(p.x * T) {
                continue;
            }
            let label = self.plat_sign_text(p.sign);
            let c = self.plat_to_screen(p.x * T, ground - 28.0);
            let (line, _) = pt.name_line_in(&label, Size::Map, tp::SIGN_TEXT, 28.0 * self.plat.px - 4.0);
            pt.line(&line, c.x - f32::from(line.width()) / 2.0, c.y, Size::Map);
        }
        let mut count = String::new();
        for (k, o) in self.plat.level.objects.iter().enumerate() {
            if !visible(o.x * T) || self.plat.at == Some(k) {
                continue;
            }
            let pic = self.plat_pic(o.item);
            let name = self.display_name(o.item as usize);
            let (top, size) = match pic {
                Pic::File(_) | Pic::Critter(_) => {
                    let s = super::render::object_scale(self.listing.item(o.item as usize).size);
                    (o.y * T - 16.0 * s - 3.0, Size::Small)
                }
                _ => (o.y * T - super::art::DOOR_H as f32 - 2.0, Size::Body),
            };
            let at = self.plat_to_screen(o.x * T, top);
            count.clear();
            if size == Size::Body {
                match self.plat_count(o.item) {
                    Some(n) => count.push_str(&tn!("common.items", n as usize, n)),
                    None if self.plat_counting() => count.push('…'),
                    None => {}
                }
            }
            let color = if o.hidden { dim } else { text };
            let mut lines = vec![(name, size, color)];
            if !count.is_empty() {
                lines.push((count.as_str(), Size::Small, dim));
            }
            plate(pt, at, &lines, fill, true, if size == Size::Body { tp::LABEL_MAX } else { slot });
        }
        self.plat_paint_note(pt, a);
    }

    /// A note in the middle of the level: still loading, why the folder could not be read, or that it is empty.
    fn plat_paint_note(&self, pt: &mut Painter, a: Rect) {
        let note = if self.is_loading() {
            t("plat.loading").to_owned()
        } else if let Some((msg, true)) = &self.message {
            tf!("plat.locked_level", msg)
        } else if self.view.is_empty() {
            t("plat.empty_level").to_owned()
        } else {
            return;
        };
        let (fill, color, _) = self.plat_label_colors(pt.cx);
        let at = v2(a.center().x, a.top() + a.height() * 0.3);
        plate(pt, at, &[(note.as_str(), Size::Body, color)], fill, true, tp::LIST_W);
    }

    /// The info bubble of what the character stands at.
    pub(super) fn plat_paint_bubble(&mut self, pt: &mut Painter) {
        if !matches!(self.plat.overlay, super::Overlay::None) || self.plat.transition.is_some() {
            return;
        }
        let (fill, text, dim) = self.plat_label_colors(pt.cx);
        let k = |a| key_label(pt.cx, a);
        let b = self.plat.body;
        let on_ground = b.grounded && b.y >= GROUND - 0.01;
        let (title, detail, hint, top) = if let Some(o) = self.plat.at.and_then(|k| self.plat.level.objects.get(k)) {
            let it = self.listing.item(o.item as usize);
            let pic = self.plat_pic(o.item);
            let mut detail = String::new();
            super::super::details::type_fallback(self.listing.ext(o.item as usize), it.is_dir(), &mut detail);
            if it.is_dir() {
                if let Some(n) = self.plat_count(o.item) {
                    detail.push_str("  ·  ");
                    detail.push_str(&tn!("common.items", n as usize, n));
                }
            } else {
                let mut size = String::new();
                super::super::format::size_human(it.size, &mut size);
                detail.push_str("  ·  ");
                detail.push_str(&size);
            }
            let mut date = String::new();
            super::super::format::date(it.modified, &mut date);
            if !date.is_empty() {
                detail.push_str("  ·  ");
                detail.push_str(&date);
            }
            let hint = match pic {
                Pic::Gate => t("plat.gate_hint").to_owned(),
                Pic::Critter(_) => tf!("plat.critter_hint", k(Action::Tag)),
                Pic::Door | Pic::Portal | Pic::Loop => {
                    tf!("plat.door_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp))
                }
                Pic::File(_) => tf!("plat.file_hint", k(Action::Interact), k(Action::Tag), k(Action::PickUp)),
            };
            let s = super::render::object_scale(it.size);
            let top = if it.is_dir() { super::art::DOOR_H as f32 } else { 16.0 * s };
            let name = self.display_name(o.item as usize).to_owned();
            (name, detail, hint, self.plat_to_screen(o.x * T, o.y * T - top - 4.0))
        } else if on_ground && (b.x - WAY_UP_X).abs() < WAY_REACH {
            let title = if self.plat.part > 0 {
                tf!("plat.back_to_part", self.plat.part)
            } else {
                tf!("plat.up_to", self.plat_parent_name())
            };
            let at = self.plat_to_screen(WAY_UP_X * T, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (title, String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else if let Some(on) =
            self.plat_way_on_text().filter(|_| on_ground && (b.x - self.plat.level.way_on_x()).abs() < WAY_REACH)
        {
            let x = self.plat.level.way_on_x() * T;
            let at = self.plat_to_screen(x, GROUND * T - super::art::DOOR_H as f32 - 30.0);
            (tf!("plat.on_to", on), String::new(), tf!("plat.way_hint", k(Action::Interact)), at)
        } else {
            return;
        };
        let a = self.plat.area;
        let half = tp::BUBBLE_W.min(a.width() - 16.0) / 2.0;
        let x = top.x.clamp(a.left() + half + 8.0, (a.right() - half - 8.0).max(a.left() + half + 8.0));
        let y = top.y.max(a.top() + tp::HUD_HEIGHT + 90.0);
        let mut lines = vec![(title.as_str(), Size::Map, text)];
        if !detail.is_empty() {
            lines.push((detail.as_str(), Size::Body, dim));
        }
        lines.push((hint.as_str(), Size::Small, dim));
        plate(pt, v2(x, y), &lines, fill, true, 2.0 * half - 2.0 * tp::PLATE_PAD);
    }
}
