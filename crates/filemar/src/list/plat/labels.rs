//! The crisp text over the level, at the screen's own resolution: names over the files and over the houses' roofs
//! (cut to the house's width), the signposts' groups on their boards, the signs of the ways at both ends, and notes
//! for a folder still loading, unreadable or empty. Text sits on a plate so it reads on any background.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size};
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_core::i18n::t;
use filemar_core::listing::group::SIZE_GROUPS;
use filemar_core::plat::house::HOUSE_W;
use filemar_core::plat::level::{GROUND, TERRACE, TILE_PX, WAY_UP_X};
use filemar_core::plat::sign::Sign;
use filemar_core::tf;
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
            Sign::Ext(id) => format!(".{}", self.core.listing.extensions().name(id).to_uppercase()),
            Sign::Size(g) => t(SIZE_GROUPS[(g as usize).min(SIZE_GROUPS.len() - 1)].1).to_owned(),
        }
    }

    /// The parent folder's name, for the way up.
    pub(super) fn plat_parent_name(&self) -> String {
        let parent = filemar_core::virtual_folder::parent(&self.core.folder, true);
        parent.as_deref().map(|p| self.plat_folder_name(p)).unwrap_or_default()
    }

    /// What the way on at the right end leads to (`None`: nowhere).
    pub(super) fn plat_way_on_text(&self) -> Option<String> {
        let (part, parts) = (self.views.plat.part, self.plat_parts());
        if part + 1 < parts {
            return Some(tf!("plat.part_of", part + 2, parts));
        }
        self.plat_next_folder().map(|p| self.plat_folder_name(&p))
    }

    pub(super) fn plat_paint_labels(&mut self, pt: &mut Painter) {
        let (fill, text, dim) = self.plat_label_colors(pt.cx);
        let a = self.views.plat.area;
        let (cam_x, w) = (self.views.plat.cam.map_or(0.0, |c| c.0), self.views.plat.canvas.w as f32);
        let visible = |x: f32| x + 4.0 * T >= cam_x && x - 4.0 * T <= cam_x + w;
        let slot = 3.0 * T * self.views.plat.px - 6.0;
        let ground = GROUND * T;
        // The ways at both ends.
        let up = if self.views.plat.part > 0 {
            tf!("plat.part_of", self.views.plat.part, self.plat_parts())
        } else {
            let name = self.plat_parent_name();
            if name.is_empty() { t("plat.top_level_short").to_owned() } else { name }
        };
        let at = self.plat_to_screen(WAY_UP_X * T, ground - super::art::DOOR_H as f32 - 3.0);
        let arrow = if self.views.plat.part > 0 { "←" } else { "↑" };
        plate(pt, at, &[(&format!("{arrow} {up}"), Size::Body, tp::WAY_UP)], fill, true, tp::LABEL_MAX);
        if let Some(on) = self.plat_way_on_text() {
            let x = self.views.plat.level.way_on_x() * T;
            let at = self.plat_to_screen(x, ground - super::art::DOOR_H as f32 - 3.0);
            plate(pt, at, &[(&format!("{on} →"), Size::Body, tp::WAY_ON)], fill, true, tp::LABEL_MAX);
        }
        for p in &self.views.plat.level.posts {
            if !visible(p.x * T) {
                continue;
            }
            let label = self.plat_sign_text(p.sign);
            let c = self.plat_to_screen(p.x * T, self.views.plat.level.floor_at(p.x) * T - 28.0);
            let (line, _) = pt.name_line_in(&label, Size::Map, tp::SIGN_TEXT, 28.0 * self.views.plat.px - 4.0);
            pt.line(&line, c.x - f32::from(line.width()) / 2.0, c.y, Size::Map);
        }
        for (k, o) in self.views.plat.level.objects.iter().enumerate() {
            if !visible(o.x * T) || self.views.plat.at == Some(k) {
                continue;
            }
            let top = super::render::pic_height(self.plat_pic(o.item));
            let at = self.plat_to_screen(o.x * T, o.y * T - top - 3.0);
            let color = if o.hidden { dim } else { text };
            let r = plate(pt, at, &[(self.display_name(o.item as usize), Size::Small, color)], fill, true, slot);
            if o.count > 1 {
                self.plat_paint_badge(pt, r, o.count);
            }
        }
        self.plat_paint_house_labels(pt);
        self.plat_paint_note(pt, a);
    }

    /// The houses' names over their roofs, cut to the house's width; the house in front shows its whole name in the
    /// info bubble instead.
    fn plat_paint_house_labels(&self, pt: &mut Painter) {
        let (fill, text, dim) = self.plat_label_colors(pt.cx);
        let (cam_x, w) = (self.views.plat.cam.map_or(0.0, |c| c.0), self.views.plat.canvas.w as f32);
        let room = HOUSE_W * T * self.views.plat.px - 2.0;
        for (k, h) in self.views.plat.level.houses.iter().enumerate() {
            if h.x1 * T < cam_x || h.x0 * T > cam_x + w || self.views.plat.house == Some(k) {
                continue;
            }
            let top = GROUND - TERRACE - filemar_core::plat::house::height(self.plat_count(h.item));
            let at = self.plat_to_screen(h.x * T, top * T - 2.0);
            let color = if h.hidden { dim } else { text };
            plate(pt, at, &[(self.display_name(h.item as usize), Size::Small, color)], fill, true, room);
        }
    }

    /// A stack's count badge at the top right of its label plate `r`.
    pub(super) fn plat_paint_badge(&self, pt: &mut Painter, r: Rect, count: u32) {
        let text = format!("×{count}");
        let line = pt.shape(&text, Size::Small, tp::WHITE);
        let w = f32::from(line.width()) + tp::PLATE_PAD * 2.0;
        let h = pt.line_height(Size::Small);
        let b = Rect::from_min_size(v2(r.right() - w * 0.5, r.top() - h * 0.6), v2(w, h));
        pt.rect(b, h / 2.0, self.core.palette.accent);
        pt.line(&line, b.left() + tp::PLATE_PAD, b.center().y, Size::Small);
    }

    /// A note in the middle of the level: still loading, why the folder could not be read, or that it is empty.
    fn plat_paint_note(&self, pt: &mut Painter, a: Rect) {
        let note = if self.is_loading() {
            t("plat.loading").to_owned()
        } else if let Some((msg, true)) = &self.message {
            tf!("plat.locked_level", msg)
        } else if self.core.view.is_empty() {
            t("plat.empty_level").to_owned()
        } else {
            return;
        };
        let (fill, color, _) = self.plat_label_colors(pt.cx);
        let at = v2(a.center().x, a.top() + a.height() * 0.3);
        plate(pt, at, &[(note.as_str(), Size::Body, color)], fill, true, tp::LIST_W);
    }
}
