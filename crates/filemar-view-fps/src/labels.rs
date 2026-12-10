//! The crisp text over the world, at the screen's own resolution: door labels on their lintels (folder name and
//! entry count, the exit sign with the parent's name, wing signs with the first and last names they hold; far doors
//! only near the crosshair), the zones' signs at the aisle, names above nearby files, the crosshair, and the panel of what it is on (name, type, size, date modified, path). A label shows only
//! where no wall stands in front of it; text sits on a plate so it reads on any texture.

use super::Target;
use super::level::Level;
use super::live::Counts;
use super::paint::FpsCanvas;
use super::prefs::Prefs;
use super::render::Camera;
use crate::model::Opening;
use crate::model::{CrosshairColor, Player};
use crate::theme as tf;
use filemar_fs::tree::FileClass;
use filemar_i18n::t;
use filemar_i18n::{tf, tn, tr_mark};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::place_label::PlaceLabel;
use filemar_ui_base::text::{Painter, Size};
use filemar_view::explore::plate::{Plate, PlateLine, PlateSide, paint_plate};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_roles::TIP_SEPARATOR;
use gpui::Rgba;
use std::borrow::Cow;

/// The message id of a zone's name: the zone of the files of class `zone`.
pub(super) fn zone_name(zone: FileClass) -> &'static str {
    match zone {
        FileClass::Document => tr_mark!("fps.zone_documents"),
        FileClass::Code => tr_mark!("fps.zone_code"),
        FileClass::Image => tr_mark!("fps.zone_images"),
        FileClass::Audio => tr_mark!("fps.zone_audio"),
        FileClass::Video => tr_mark!("fps.zone_videos"),
        FileClass::Archive => tr_mark!("fps.zone_archives"),
        FileClass::Binary => tr_mark!("fps.zone_programs"),
        FileClass::Other => tr_mark!("fps.zone_other"),
    }
}

/// Who looks and through what: the player and the camera of the frame.
#[derive(Clone, Copy)]
pub(crate) struct Sight<'a> {
    pub(crate) cam: &'a Camera,
    pub(crate) player: Player,
}

impl Sight<'_> {
    /// Screen x and depth of world point `(x, y)`; `None` behind the player.
    fn project(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        self.cam.project(&self.player, x, y)
    }
}

impl FpsCanvas {
    /// Window position of world image point `(x, y)`.
    fn to_window(&self, x: f32, y: f32) -> V2 {
        let (a, c) = (self.area, &self.canvas);
        v2(a.left() + x * a.width() / c.image.w.max(1) as f32, a.top() + y * a.height() / c.image.h.max(1) as f32)
    }

    /// Whether world image column `x` shows something at least as far as `depth`.
    fn column_clear(&self, x: f32, depth: f32) -> bool {
        let c = &self.canvas;
        x >= 0.0 && (x as usize) < c.image.w && c.z[x as usize] >= depth - 0.3
    }

    /// The labels of `level`'s doors, signs and nearby files, as `sight` sees them.
    pub(crate) fn paint_labels(
        &self,
        vcx: &mut ViewMut<'_>,
        pt: &mut Painter,
        sight: Sight<'_>,
        level: &Level,
        counts: &Counts,
        prefs: &Prefs,
    ) {
        let Plate { fill, text, dim } = prefs.plate;
        let mut buf = String::new();
        for (d, door) in level.room.doors() {
            let (fx, fy) = door.front(0.0);
            let Some((sx, depth)) = sight.project(fx, fy) else { continue };
            if depth > tf::DOOR_FAR_RANGE || !self.column_clear(sx, depth) {
                continue;
            }
            // Far doors show their name only near the crosshair, so a look along the gallery reads it like a sign.
            let far = depth > tf::DOOR_LABEL_RANGE;
            let cone = self.canvas.image.w as f32 * tf::FAR_LABEL_CONE;
            if far && (sx - self.canvas.image.w as f32 / 2.0).abs() > cone {
                continue;
            }
            let height = self.doors.get(d.slot()).map_or(tf::DOOR_MAX, |l| l.height);
            let at = self.to_window(sx, sight.cam.y_at(door.z + height + 0.03, depth));
            let size = if depth < 2.5 {
                Size::Map
            } else if depth < 5.0 {
                Size::Body
            } else {
                Size::Small
            };
            buf.clear();
            let (title, color): (Cow<'_, str>, Rgba) = match door.opening {
                Opening::Exit => {
                    // A parent is never a saved search, which alone needs the settings to be named.
                    let name = vcx.core.parent(true).map(|p| p.label(&[]).into_owned()).unwrap_or_default();
                    let title =
                        if name.is_empty() { Cow::Borrowed(t("fps.exit")) } else { tf!("fps.exit_to", name).into() };
                    (title, tf::EXIT_SIGN)
                }
                Opening::Back => (Cow::Borrowed(t("fps.back_to_hall")), tf::WING_SIGN),
                Opening::Wing(w) => {
                    let n = level.plan[w].range.len();
                    buf.push_str(&tn!("common.items", n, n));
                    (level.wing_range(&vcx.read(), w).into(), tf::WING_SIGN)
                }
                Opening::Folder(i) => {
                    match counts.count(&vcx.read(), i) {
                        Some(n) => buf.push_str(&tn!("common.items", n as usize, n)),
                        None if counts.counting() => buf.push('…'),
                        None => {}
                    }
                    (Cow::Borrowed(vcx.display_name(i)), text)
                }
            };
            let color = if size == Size::Small && color == text { dim } else { color };
            let mut lines = vec![PlateLine::new(title.as_ref(), size, color)];
            if !buf.is_empty() && size != Size::Small {
                lines.push(PlateLine::new(buf.as_str(), Size::Small, dim));
            }
            paint_plate(pt, at, &lines, fill, PlateSide::Above, tf::LABEL_MAX);
        }
        for sign in level.room.signs() {
            let Some((sx, depth)) = sight.project(sign.x, sign.y) else { continue };
            if depth > tf::SIGN_LABEL_RANGE || !self.column_clear(sx, depth) {
                continue;
            }
            let label = tf!("fps.zone_sign", t(zone_name(sign.zone)), sign.count);
            let at = self.to_window(sx, sight.cam.y_at(sign.z, depth));
            let size = if depth < 4.0 { Size::Body } else { Size::Small };
            paint_plate(
                pt,
                at,
                &[PlateLine::new(label.as_str(), size, tf::ZONE_SIGN)],
                fill,
                PlateSide::Above,
                tf::LABEL_MAX,
            );
        }
        for s in &self.sprites {
            let Some(item) = s.item.filter(|_| s.depth > 0.0 && s.depth <= tf::FILE_LABEL_RANGE) else { continue };
            let Some((sx, depth)) = sight.project(s.x, s.y) else { continue };
            if !self.column_clear(sx, depth) {
                continue;
            }
            let lift = if s.look.tagged { 0.32 } else { 0.06 };
            let at = self.to_window(sx, sight.cam.y_at(s.z + s.scale + lift, depth));
            let name = vcx.display_name(item);
            paint_plate(pt, at, &[PlateLine::new(name, Size::Small, text)], fill, PlateSide::Above, tf::LABEL_MAX);
        }
    }
}

/// The crosshair in the middle of `area`.
pub(crate) fn paint_crosshair(vcx: &ViewRead<'_>, pt: &mut Painter, area: Rect, prefs: &Prefs) {
    let s = &prefs.own;
    let arm = s.crosshair.arm();
    let color = match s.crosshair_color {
        CrosshairColor::Accent => vcx.core.palette().accent,
        CrosshairColor::White => tf::WHITE,
        CrosshairColor::Green => tf::GREEN,
        CrosshairColor::Yellow => tf::YELLOW,
    };
    let c = area.center();
    let (g, w) = (tf::CROSSHAIR_GAP, tf::CROSSHAIR_W);
    let arms = [
        Rect::from_min_max(v2(c.x - g - arm, c.y - w / 2.0), v2(c.x - g, c.y + w / 2.0)),
        Rect::from_min_max(v2(c.x + g, c.y - w / 2.0), v2(c.x + g + arm, c.y + w / 2.0)),
        Rect::from_min_max(v2(c.x - w / 2.0, c.y - g - arm), v2(c.x + w / 2.0, c.y - g)),
        Rect::from_min_max(v2(c.x - w / 2.0, c.y + g), v2(c.x + w / 2.0, c.y + g + arm)),
    ];
    for r in arms {
        pt.rect(r.shrink2(v2(-1.0, -1.0)), 1.0, tf::OUTLINE);
    }
    for r in arms {
        pt.rect(r, 0.0, color);
    }
}

/// The panel of what the crosshair is on (`aim`, in `level`'s room), at the top of `area`.
pub(crate) fn paint_aimed(
    vcx: &ViewRead<'_>,
    pt: &mut Painter,
    area: Rect,
    level: &Level,
    aim: Option<Target>,
    counts: &Counts,
    prefs: &Prefs,
) {
    let Some(target) = aim else { return };
    let Plate { fill, text, dim } = prefs.plate;
    let at = v2(area.center().x, area.top() + tf::PANEL_TOP);
    let (title, detail, path) = match (target, level.target_item(target)) {
        (_, Some(item)) => {
            let it = vcx.core.listing().item(item);
            let mut detail = String::new();
            filemar_view::rows::type_fallback(&vcx.core.listing().file_type(item), &mut detail);
            if it.is_dir() {
                if let Some(n) = counts.count(vcx, item) {
                    detail.push_str(TIP_SEPARATOR);
                    detail.push_str(&tn!("common.items", n as usize, n));
                }
            } else {
                let mut size = String::new();
                filemar_ui_base::format::size_human(it.size, &mut size);
                detail.push_str(TIP_SEPARATOR);
                detail.push_str(&size);
            }
            let mut date = String::new();
            filemar_ui_base::format::date(it.modified, &mut date);
            if !date.is_empty() {
                detail.push_str(TIP_SEPARATOR);
                detail.push_str(&date);
            }
            let path = vcx.item_location(item).map(|f| f.to_string()).unwrap_or_default();
            (vcx.display_name(item).to_owned(), detail, path)
        }
        (Target::Door(d), None) => match level.room.door(d).map(|door| door.opening) {
            Some(Opening::Exit) => {
                let path = vcx.core.parent(true).map(|p| p.address(&[]).into_owned()).unwrap_or_default();
                (t("fps.exit").to_owned(), t("fps.exit_hint").to_owned(), path)
            }
            Some(Opening::Back) => (t("fps.back_to_hall").to_owned(), String::new(), String::new()),
            Some(Opening::Wing(w)) => {
                let n = level.plan[w].range.len();
                (level.wing_range(vcx, w), tn!("common.items", n, n), String::new())
            }
            Some(Opening::Folder(_)) | None => return,
        },
        (Target::File(_), None) => return,
    };
    let mut lines = vec![PlateLine::new(title.as_str(), Size::Map, text)];
    if !detail.is_empty() {
        lines.push(PlateLine::new(detail.as_str(), Size::Body, dim));
    }
    if !path.is_empty() {
        lines.push(PlateLine::new(path.as_str(), Size::Small, dim));
    }
    paint_plate(pt, at, &lines, fill, PlateSide::Below, tf::PANEL_W - 2.0 * tf::PLATE_PAD);
}
