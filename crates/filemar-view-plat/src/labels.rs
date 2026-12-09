//! The crisp text over the level, at the screen's own resolution: names over the files and over the houses' roofs
//! (cut to the house's width), the signposts' groups on their boards, the signs of the ways at both ends, and notes
//! for a folder still loading, unreadable or empty. Text sits on a plate so it reads on any background.

use super::Stage;
use crate::model::HOUSE_W;
use crate::model::Sign;
use crate::model::{GROUND, TERRACE, TILE_PX, WAY_UP_X};
use crate::theme as tp;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::place_label::PlaceLabel;
use filemar_ui_base::text::{Painter, Size};
use filemar_view::explore::plate::{Plate, PlateLine, PlateSide, paint_plate};
use filemar_view::view_cx::ViewRead;
use std::borrow::Cow;

const T: f32 = TILE_PX as f32;
/// The signs of names starting with a digit and with anything but a letter or a digit.
const DIGITS: &str = "0–9";
const SYMBOLS: &str = "#";
/// The arrows of the ways: up to the parent folder (also the Up key, which always enters), back to the part before
/// and on to what comes next.
pub(super) const ARROW_UP: &str = "↑";
const ARROW_BACK: &str = "←";
const ARROW_ON: &str = "→";

/// The colors of labels on plates.
pub(super) fn label_colors(settings: &filemar_core::settings::Settings) -> Plate {
    if super::PREFS.get(&settings.views).high_contrast { Plate::HIGH_CONTRAST } else { tp::PLATE_LOOK }
}

/// What a signpost of group `sign` says.
pub(super) fn sign_text(vcx: &ViewRead<'_>, sign: Sign) -> Cow<'static, str> {
    match sign {
        Sign::None => Cow::Borrowed(""),
        Sign::Folders => Cow::Borrowed(t("common.folders")),
        Sign::Letter(c) => Cow::Owned(c.to_string()),
        Sign::Digits => Cow::Borrowed(DIGITS),
        Sign::Symbols => Cow::Borrowed(SYMBOLS),
        Sign::Year(y) => Cow::Owned(y.to_string()),
        Sign::NoDate => Cow::Borrowed(t("plat.sign_no_date")),
        Sign::Ext(None) => Cow::Borrowed(t("plat.sign_no_extension")),
        Sign::Ext(Some(id)) => match vcx.core.listing().extensions().get(id) {
            Some(ext) => Cow::Owned(format!(".{}", ext.as_str().to_uppercase())),
            None => Cow::Borrowed(""),
        },
        Sign::Size(g) => Cow::Borrowed(t(g.label())),
    }
}

/// The parent folder's name, for the way up (a parent is never a saved search, which alone needs the settings to be
/// named).
pub(super) fn parent_name(vcx: &ViewRead<'_>) -> String {
    vcx.core.parent(true).map(|p| p.label(&[]).into_owned()).unwrap_or_default()
}

impl Stage<'_> {
    /// What the way on at the right end leads to (`None`: nowhere).
    pub(super) fn way_on_text(&self, vcx: &ViewRead<'_>) -> Option<String> {
        if let Some(next) = self.course.part.next(vcx.core.shown().view().len()) {
            return Some(tf!("plat.part_of", next.number(), super::parts(vcx)));
        }
        self.watch.next_folder().map(|p| p.label(&[]).into_owned())
    }

    /// The names over the files and houses, the signposts' groups, the ways' signs and the level's note.
    pub(super) fn paint_labels(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let Plate { fill, text, dim } = label_colors(vcx.host().settings(pt.cx));
        let a = self.paint.area;
        let (cam_x, w) = (self.camera.cam.map_or(0.0, |c| c.x), self.paint.canvas.w as f32);
        let visible = |x: f32| x + 4.0 * T >= cam_x && x - 4.0 * T <= cam_x + w;
        let slot = 3.0 * T * self.paint.px - 6.0;
        let ground = GROUND * T;
        let course = self.course;
        // The ways at both ends.
        let up = match course.part.prev() {
            Some(prev) => tf!("plat.part_of", prev.number(), super::parts(vcx)),
            None => {
                let name = parent_name(vcx);
                if name.is_empty() { t("plat.top_level_short").to_owned() } else { name }
            }
        };
        let at = self.screen_at(WAY_UP_X * T, ground - super::art::DOOR_H as f32 - 3.0);
        let arrow = if course.part.prev().is_some() { ARROW_BACK } else { ARROW_UP };
        paint_plate(
            pt,
            at,
            &[PlateLine::new(&format!("{arrow} {up}"), Size::Body, tp::WAY_UP)],
            fill,
            PlateSide::Above,
            tp::LABEL_MAX,
        );
        if let Some(on) = self.way_on_text(vcx) {
            let x = course.level.way_on_x() * T;
            let at = self.screen_at(x, ground - super::art::DOOR_H as f32 - 3.0);
            paint_plate(
                pt,
                at,
                &[PlateLine::new(&format!("{on} {ARROW_ON}"), Size::Body, tp::WAY_ON)],
                fill,
                PlateSide::Above,
                tp::LABEL_MAX,
            );
        }
        for p in &course.level.posts {
            if !visible(p.x * T) {
                continue;
            }
            let label = sign_text(vcx, p.sign);
            let c = self.screen_at(p.x * T, course.level.floor_at(p.x) * T - 28.0);
            let (line, _) = pt.name_line_in(&label, Size::Map, tp::SIGN_TEXT, 28.0 * self.paint.px - 4.0);
            pt.line(&line, c.x - f32::from(line.width()) / 2.0, c.y, Size::Map);
        }
        for (k, o) in course.level.objects_by_ix() {
            if !visible(o.x * T) || course.at == Some(k) {
                continue;
            }
            let top = self.exhibit(vcx, o.item).height();
            let at = self.screen_at(o.x * T, o.y * T - top - 3.0);
            let color = if o.hidden { dim } else { text };
            let r = paint_plate(
                pt,
                at,
                &[PlateLine::new(vcx.display_name(o.item), Size::Small, color)],
                fill,
                PlateSide::Above,
                slot,
            );
            if o.count > 1 {
                paint_badge(vcx, pt, r, o.count);
            }
        }
        self.paint_house_labels(vcx, pt);
        paint_note(vcx, pt, a);
    }

    /// The houses' names over their roofs, cut to the house's width; the house in front shows its whole name in the
    /// info bubble instead.
    fn paint_house_labels(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let Plate { fill, text, dim } = label_colors(vcx.host().settings(pt.cx));
        let (cam_x, w) = (self.camera.cam.map_or(0.0, |c| c.x), self.paint.canvas.w as f32);
        let room = HOUSE_W * T * self.paint.px - 2.0;
        for (k, h) in self.course.level.houses_by_ix() {
            if h.x1 * T < cam_x || h.x0 * T > cam_x + w || self.course.house == Some(k) {
                continue;
            }
            let top = GROUND - TERRACE - crate::model::house_height(self.watch.count(vcx, h.item));
            let at = self.screen_at(h.x * T, top * T - 2.0);
            let color = if h.hidden { dim } else { text };
            paint_plate(
                pt,
                at,
                &[PlateLine::new(vcx.display_name(h.item), Size::Small, color)],
                fill,
                PlateSide::Above,
                room,
            );
        }
    }
}

/// A stack's count badge at the top right of its label plate `r`.
fn paint_badge(vcx: &ViewRead<'_>, pt: &mut Painter, r: Rect, count: u32) {
    let text = format!("×{count}");
    let line = pt.shape(&text, Size::Small, tp::WHITE);
    let w = f32::from(line.width()) + tp::PLATE_PAD * 2.0;
    let h = pt.line_height(Size::Small);
    let b = Rect::from_min_size(v2(r.right() - w * 0.5, r.top() - h * 0.6), v2(w, h));
    pt.rect(b, h / 2.0, vcx.core.palette().accent);
    pt.line(&line, b.left() + tp::PLATE_PAD, b.center().y, Size::Small);
}

/// A note in the middle of the level (`a`): still loading, why the folder could not be read, or that it is empty.
fn paint_note(vcx: &ViewRead<'_>, pt: &mut Painter, a: Rect) {
    let note = if vcx.is_loading() {
        t("plat.loading").to_owned()
    } else if let Some(msg) = vcx.status().error_message {
        tf!("plat.locked_level", msg)
    } else if vcx.core.shown().view().is_empty() {
        t("plat.empty_level").to_owned()
    } else {
        return;
    };
    let Plate { fill, text: color, .. } = label_colors(vcx.host().settings(pt.cx));
    let at = v2(a.center().x, a.top() + a.height() * 0.3);
    paint_plate(pt, at, &[PlateLine::new(note.as_str(), Size::Body, color)], fill, PlateSide::Above, tp::LIST_W);
}
