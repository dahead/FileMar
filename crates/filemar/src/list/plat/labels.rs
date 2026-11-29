//! The crisp text over the level, at the screen's own resolution: names over the files and over the houses' roofs
//! (cut to the house's width), the signposts' groups on their boards, the signs of the ways at both ends, and notes
//! for a folder still loading, unreadable or empty. Text sits on a plate so it reads on any background.

use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size};
use super::Plat;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_fs::listing::SIZE_GROUPS;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_scenes::plat::HOUSE_W;
use filemar_scenes::plat::Sign;
use filemar_scenes::plat::{GROUND, TERRACE, TILE_PX, WAY_UP_X};
use gpui::Rgba;
use std::borrow::Cow;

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

impl Plat {
    /// The plate color and the text colors (bright, dim) of labels.
    pub(super) fn label_colors(&self, cx: &gpui::App) -> (Rgba, Rgba, Rgba) {
        if Shared::get(cx).settings().plat.high_contrast {
            (tp::PLATE_SOLID, tp::WHITE, tp::WHITE)
        } else {
            (tp::PLATE, tp::PLATE_TEXT, tp::PLATE_DIM)
        }
    }

    /// What a signpost of group `sign` says.
    pub(super) fn sign_text(&self, vcx: &ViewRead<'_>, sign: Sign) -> Cow<'static, str> {
        match sign {
            Sign::None => Cow::Borrowed(""),
            Sign::Folders => Cow::Borrowed(t("common.folders")),
            Sign::Letter(c) => Cow::Owned(c.to_string()),
            Sign::Digits => Cow::Borrowed("0–9"),
            Sign::Symbols => Cow::Borrowed("#"),
            Sign::Year(y) => Cow::Owned(y.to_string()),
            Sign::NoDate => Cow::Borrowed(t("plat.sign_no_date")),
            Sign::Ext(0) => Cow::Borrowed(t("plat.sign_no_extension")),
            Sign::Ext(id) => Cow::Owned(format!(".{}", vcx.core.listing().extensions().name(id).to_uppercase())),
            Sign::Size(g) => Cow::Borrowed(t(SIZE_GROUPS[(g as usize).min(SIZE_GROUPS.len() - 1)].1)),
        }
    }

    /// The parent folder's name, for the way up.
    pub(super) fn parent_name(&self, vcx: &ViewRead<'_>) -> String {
        let parent = vcx.core.place().parent(true);
        parent.as_deref().map(|p| self.folder_name(p).into_owned()).unwrap_or_default()
    }

    /// What the way on at the right end leads to (`None`: nowhere).
    pub(super) fn way_on_text(&self, vcx: &ViewRead<'_>) -> Option<String> {
        let (part, parts) = (self.course.part, self.parts(vcx));
        if part + 1 < parts {
            return Some(tf!("plat.part_of", part + 2, parts));
        }
        self.next_folder().map(|p| self.folder_name(&p).into_owned())
    }

    pub(super) fn paint_labels(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter) {
        let (fill, text, dim) = self.label_colors(pt.cx);
        let a = self.paint.area;
        let (cam_x, w) = (self.camera.cam.map_or(0.0, |c| c.0), self.paint.canvas.w as f32);
        let visible = |x: f32| x + 4.0 * T >= cam_x && x - 4.0 * T <= cam_x + w;
        let slot = 3.0 * T * self.paint.px - 6.0;
        let ground = GROUND * T;
        // The ways at both ends.
        let up = if self.course.part > 0 {
            tf!("plat.part_of", self.course.part, self.parts(&vcx.read()))
        } else {
            let name = self.parent_name(&vcx.read());
            if name.is_empty() { t("plat.top_level_short").to_owned() } else { name }
        };
        let at = self.to_screen(WAY_UP_X * T, ground - super::art::DOOR_H as f32 - 3.0);
        let arrow = if self.course.part > 0 { "←" } else { "↑" };
        plate(pt, at, &[(&format!("{arrow} {up}"), Size::Body, tp::WAY_UP)], fill, true, tp::LABEL_MAX);
        if let Some(on) = self.way_on_text(&vcx.read()) {
            let x = self.course.level.way_on_x() * T;
            let at = self.to_screen(x, ground - super::art::DOOR_H as f32 - 3.0);
            plate(pt, at, &[(&format!("{on} →"), Size::Body, tp::WAY_ON)], fill, true, tp::LABEL_MAX);
        }
        for p in &self.course.level.posts {
            if !visible(p.x * T) {
                continue;
            }
            let label = self.sign_text(&vcx.read(), p.sign);
            let c = self.to_screen(p.x * T, self.course.level.floor_at(p.x) * T - 28.0);
            let (line, _) = pt.name_line_in(&label, Size::Map, tp::SIGN_TEXT, 28.0 * self.paint.px - 4.0);
            pt.line(&line, c.x - f32::from(line.width()) / 2.0, c.y, Size::Map);
        }
        for (k, o) in self.course.level.objects.iter().enumerate() {
            if !visible(o.x * T) || self.course.at == Some(k) {
                continue;
            }
            let top = super::render::pic_height(self.pic(&vcx.read(), o.item));
            let at = self.to_screen(o.x * T, o.y * T - top - 3.0);
            let color = if o.hidden { dim } else { text };
            let r = plate(pt, at, &[(vcx.display_name(o.item), Size::Small, color)], fill, true, slot);
            if o.count > 1 {
                self.paint_badge(&vcx.read(), pt, r, o.count);
            }
        }
        self.paint_house_labels(&vcx.read(), pt);
        self.paint_note(&vcx.read(), pt, a);
    }

    /// The houses' names over their roofs, cut to the house's width; the house in front shows its whole name in the
    /// info bubble instead.
    fn paint_house_labels(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let (fill, text, dim) = self.label_colors(pt.cx);
        let (cam_x, w) = (self.camera.cam.map_or(0.0, |c| c.0), self.paint.canvas.w as f32);
        let room = HOUSE_W * T * self.paint.px - 2.0;
        for (k, h) in self.course.level.houses.iter().enumerate() {
            if h.x1 * T < cam_x || h.x0 * T > cam_x + w || self.course.house == Some(k) {
                continue;
            }
            let top = GROUND - TERRACE - filemar_scenes::plat::house_height(self.count(vcx, h.item));
            let at = self.to_screen(h.x * T, top * T - 2.0);
            let color = if h.hidden { dim } else { text };
            plate(pt, at, &[(vcx.display_name(h.item), Size::Small, color)], fill, true, room);
        }
    }

    /// A stack's count badge at the top right of its label plate `r`.
    pub(super) fn paint_badge(&self, vcx: &ViewRead<'_>, pt: &mut Painter, r: Rect, count: u32) {
        let text = format!("×{count}");
        let line = pt.shape(&text, Size::Small, tp::WHITE);
        let w = f32::from(line.width()) + tp::PLATE_PAD * 2.0;
        let h = pt.line_height(Size::Small);
        let b = Rect::from_min_size(v2(r.right() - w * 0.5, r.top() - h * 0.6), v2(w, h));
        pt.rect(b, h / 2.0, vcx.core.palette().accent);
        pt.line(&line, b.left() + tp::PLATE_PAD, b.center().y, Size::Small);
    }

    /// A note in the middle of the level: still loading, why the folder could not be read, or that it is empty.
    fn paint_note(&self, vcx: &ViewRead<'_>, pt: &mut Painter, a: Rect) {
        let note = if vcx.is_loading() {
            t("plat.loading").to_owned()
        } else if let Some(msg) = vcx.error_message() {
            tf!("plat.locked_level", msg)
        } else if vcx.core.shown().view().is_empty() {
            t("plat.empty_level").to_owned()
        } else {
            return;
        };
        let (fill, color, _) = self.label_colors(pt.cx);
        let at = v2(a.center().x, a.top() + a.height() * 0.3);
        plate(pt, at, &[(note.as_str(), Size::Body, color)], fill, true, tp::LIST_W);
    }
}
