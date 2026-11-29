//! The crisp text over the world, at the screen's own resolution: door labels on their lintels (folder name and
//! entry count, the exit sign with the parent's name, wing signs with the first and last names they hold; far doors
//! only near the crosshair), the zones' signs at the aisle, names above nearby files, the crosshair, and the panel of what it is on (name, type, size, date modified, path). A label shows only
//! where no wall stands in front of it; text sits on a plate so it reads on any texture.

use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size};
use super::Fps;
use super::Target;
use super::render::Camera;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_i18n::t;
use filemar_i18n::{tf, tn, tr_mark};
use filemar_scenes::fps::Opening;
use filemar_scenes::fps::{CrosshairColor, CrosshairSize};
use gpui::Rgba;
use std::borrow::Cow;

/// The message id of a zone's name (zones are the file classes' art indices).
pub(super) fn zone_name(zone: u8) -> &'static str {
    match zone {
        0 => tr_mark!("fps.zone_documents"),
        1 => tr_mark!("fps.zone_code"),
        2 => tr_mark!("fps.zone_images"),
        3 => tr_mark!("fps.zone_audio"),
        4 => tr_mark!("fps.zone_videos"),
        5 => tr_mark!("fps.zone_archives"),
        6 => tr_mark!("fps.zone_programs"),
        _ => tr_mark!("fps.zone_other"),
    }
}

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
    let size = v2(w + 2.0 * tf::PLATE_PAD, h + tf::PLATE_PAD);
    let top = if above { at.y - size.y } else { at.y };
    let r = Rect::from_min_size(v2(at.x - size.x / 2.0, top), size);
    pt.rect(r, tf::PLATE_RADIUS, fill);
    let mut y = r.top() + tf::PLATE_PAD / 2.0;
    for (line, size, lh) in shaped {
        let x = r.center().x - f32::from(line.width()) / 2.0;
        pt.line(&line, x, y + lh / 2.0, size);
        y += lh;
    }
    r
}

impl Fps {
    /// The plate color and the text colors (bright, dim) of labels.
    pub(super) fn label_colors(&self, cx: &gpui::App) -> (Rgba, Rgba, Rgba) {
        if Shared::get(cx).settings().fps.high_contrast {
            (tf::PLATE_SOLID, tf::WHITE, tf::WHITE)
        } else {
            (tf::PLATE, tf::PLATE_TEXT, tf::PLATE_DIM)
        }
    }

    /// Window position of world image point `(x, y)`.
    fn to_window(&self, x: f32, y: f32) -> V2 {
        let (a, c) = (self.paint.area, &self.paint.canvas);
        v2(a.left() + x * a.width() / c.w.max(1) as f32, a.top() + y * a.height() / c.h.max(1) as f32)
    }

    /// Whether world image column `x` shows something at least as far as `depth`.
    fn column_clear(&self, x: f32, depth: f32) -> bool {
        let c = &self.paint.canvas;
        x >= 0.0 && (x as usize) < c.w && c.z[x as usize] >= depth - 0.3
    }

    pub(super) fn paint_labels(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, cam: &Camera) {
        let (fill, text, dim) = self.label_colors(pt.cx);
        let p = self.steer.player;
        let mut buf = String::new();
        for (d, door) in self.level.room.doors().iter().enumerate() {
            let (fx, fy) = (door.x as f32 + 0.5 + door.nx as f32 * 0.5, door.y as f32 + 0.5 + door.ny as f32 * 0.5);
            let Some((sx, depth)) = cam.project(&p, fx, fy) else { continue };
            if depth > tf::DOOR_FAR_RANGE || !self.column_clear(sx, depth) {
                continue;
            }
            // Far doors show their name only near the crosshair, so a look along the gallery reads it like a sign.
            let far = depth > tf::DOOR_LABEL_RANGE;
            let cone = self.paint.canvas.w as f32 * tf::FAR_LABEL_CONE;
            if far && (sx - self.paint.canvas.w as f32 / 2.0).abs() > cone {
                continue;
            }
            let height = self.paint.doors.get(d).map_or(tf::DOOR_MAX, |l| l.height);
            let at = self.to_window(sx, cam.y_at(door.z + height + 0.03, depth));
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
                    let parent = vcx.core.place().parent(true);
                    let name = parent.as_deref().map(|p| self.folder_name(p).into_owned()).unwrap_or_default();
                    let title =
                        if name.is_empty() { Cow::Borrowed(t("fps.exit")) } else { tf!("fps.exit_to", name).into() };
                    (title, tf::EXIT_SIGN)
                }
                Opening::Back => (Cow::Borrowed(t("fps.back_to_hall")), tf::WING_SIGN),
                Opening::Wing(w) => {
                    let n = self.level.plan.wings[w as usize].range.len();
                    buf.push_str(&tn!("common.items", n, n));
                    (self.wing_range(&vcx.read(), w).into(), tf::WING_SIGN)
                }
                Opening::Folder(i) => {
                    match self.count(&vcx.read(), i) {
                        Some(n) => buf.push_str(&tn!("common.items", n as usize, n)),
                        None if self.counting() => buf.push('…'),
                        None => {}
                    }
                    (Cow::Borrowed(vcx.display_name(i)), text)
                }
            };
            let color = if size == Size::Small && color == text { dim } else { color };
            let mut lines = vec![(title.as_ref(), size, color)];
            if !buf.is_empty() && size != Size::Small {
                lines.push((buf.as_str(), Size::Small, dim));
            }
            plate(pt, at, &lines, fill, true, tf::LABEL_MAX);
        }
        for sign in self.level.room.signs() {
            let Some((sx, depth)) = cam.project(&p, sign.x, sign.y) else { continue };
            if depth > tf::SIGN_LABEL_RANGE || !self.column_clear(sx, depth) {
                continue;
            }
            let label = tf!("fps.zone_sign", t(zone_name(sign.zone)), sign.count);
            let at = self.to_window(sx, cam.y_at(sign.z, depth));
            let size = if depth < 4.0 { Size::Body } else { Size::Small };
            plate(pt, at, &[(label.as_str(), size, tf::ZONE_SIGN)], fill, true, tf::LABEL_MAX);
        }
        for s in &self.paint.sprites {
            let Some(item) = s.item.filter(|_| s.depth > 0.0 && s.depth <= tf::FILE_LABEL_RANGE) else { continue };
            let Some((sx, depth)) = cam.project(&p, s.x, s.y) else { continue };
            if !self.column_clear(sx, depth) {
                continue;
            }
            let lift = if s.look & super::render::TAGGED != 0 { 0.32 } else { 0.06 };
            let at = self.to_window(sx, cam.y_at(s.z + s.scale + lift, depth));
            let name = vcx.display_name(item);
            plate(pt, at, &[(name, Size::Small, text)], fill, true, tf::LABEL_MAX);
        }
    }

    /// The name a folder path shows (a drive's label in "This PC").
    pub(super) fn folder_name<'a>(&self, path: &'a std::path::Path) -> std::borrow::Cow<'a, str> {
        if crate::archive::kind_of(path).is_this_pc() {
            return std::borrow::Cow::Borrowed(t("common.this_pc"));
        }
        path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy())
    }

    pub(super) fn paint_crosshair(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let s = &Shared::get(pt.cx).settings().fps;
        let arm = tf::CROSSHAIR[match s.crosshair {
            CrosshairSize::Small => 0,
            CrosshairSize::Medium => 1,
            CrosshairSize::Large => 2,
        }];
        let color = match s.crosshair_color {
            CrosshairColor::Accent => vcx.core.palette().accent,
            CrosshairColor::White => tf::WHITE,
            CrosshairColor::Green => tf::GREEN,
            CrosshairColor::Yellow => tf::YELLOW,
        };
        let c = self.paint.area.center();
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

    /// The panel of what the crosshair is on, at the top.
    pub(super) fn paint_aimed(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let Some(target) = self.arms.aim else { return };
        let (fill, text, dim) = self.label_colors(pt.cx);
        let at = v2(self.paint.area.center().x, self.paint.area.top() + tf::PANEL_TOP);
        let (title, detail, path) = match (target, self.target_item(target)) {
            (_, Some(item)) => {
                let it = vcx.core.listing().item(item);
                let mut detail = String::new();
                super::super::details::type_fallback(vcx.core.listing().ext(item), it.is_dir(), &mut detail);
                if it.is_dir() {
                    if let Some(n) = self.count(vcx, item) {
                        detail.push_str("  ·  ");
                        detail.push_str(&tn!("common.items", n as usize, n));
                    }
                } else {
                    let mut size = String::new();
                    crate::format::size_human(it.size, &mut size);
                    detail.push_str("  ·  ");
                    detail.push_str(&size);
                }
                let mut date = String::new();
                crate::format::date(it.modified, &mut date);
                if !date.is_empty() {
                    detail.push_str("  ·  ");
                    detail.push_str(&date);
                }
                let path = vcx.item_path(item).to_string_lossy().into_owned();
                (vcx.display_name(item).to_owned(), detail, path)
            }
            (Target::Door(d), None) => match self.level.room.doors()[d as usize].opening {
                Opening::Exit => {
                    let parent = vcx.core.place().parent(true);
                    let path = parent.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                    (t("fps.exit").to_owned(), t("fps.exit_hint").to_owned(), path)
                }
                Opening::Back => (t("fps.back_to_hall").to_owned(), String::new(), String::new()),
                Opening::Wing(w) => {
                    let n = self.level.plan.wings[w as usize].range.len();
                    (self.wing_range(vcx, w), tn!("common.items", n, n), String::new())
                }
                Opening::Folder(_) => return,
            },
            (Target::File(_), None) => return,
        };
        let mut lines = vec![(title.as_str(), Size::Map, text)];
        if !detail.is_empty() {
            lines.push((detail.as_str(), Size::Body, dim));
        }
        if !path.is_empty() {
            lines.push((path.as_str(), Size::Small, dim));
        }
        plate(pt, at, &lines, fill, false, tf::PANEL_W - 2.0 * tf::PLATE_PAD);
    }
}
