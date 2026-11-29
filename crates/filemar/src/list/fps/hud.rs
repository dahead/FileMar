//! The status bar along the bottom, like the games' but every number means something: the path as breadcrumbs (a
//! click goes there) with the wing, the level (how deep the folder lies), the room's items, the folder's size, the
//! tagged and the carried count, and the armor gauge (the drive's free space). Above it the carried files, the
//! weapons and the last message; at the top left the controls until the mouse was captured once.

use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::Fps;
use super::labels::plate;
use crate::list::view_cx::{ListRequest, ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_scenes::fps::Action;
use std::path::PathBuf;

/// The clickable parts of the last frame's overlays.
#[derive(Default)]
pub(super) struct Hits {
    pub(crate) crumbs: Vec<(Rect, PathBuf)>,
    /// Rows and buttons of an open panel: their rectangle and what they stand for.
    pub(crate) rows: Vec<(Rect, usize)>,
    /// The open panel's frame (a click inside it keeps it open).
    pub(crate) panel: Rect,
    /// The automap's visited folders.
    pub(crate) places: Vec<(Rect, PathBuf)>,
}

/// The folders from the top down to `folder`.
fn chain(folder: &std::path::Path) -> Vec<PathBuf> {
    let mut out = vec![folder.to_path_buf()];
    while out.len() < 32 {
        let Some(parent) = filemar_fs::path::Place::parent_of(
            out.last().map_or(folder, |p| p.as_path()),
            true,
            &filemar_platform::place_rules(),
        ) else {
            break;
        };
        out.push(parent);
    }
    out.reverse();
    out
}

/// The key bound to `a`, as shown to the user.
pub(super) fn key_label(cx: &gpui::App, a: Action) -> String {
    let k = Shared::get(cx).settings().fps.keys.get(a);
    match k {
        "/" | "," | "." | ";" | "-" | "=" | "[" | "]" => k.to_owned(),
        _ => {
            let mut c = k.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        }
    }
}

impl Fps {
    pub(super) fn paint_hud(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter) {
        let a = self.paint.area;
        let bar = Rect::from_min_max(v2(a.left(), a.bottom() - tf::HUD_HEIGHT), a.max);
        pt.rect(bar, 0.0, tf::HUD_BG);
        let y = bar.center().y;
        let (text, dim) = (tf::PLATE_TEXT, tf::PLATE_DIM);
        // Right side first: the breadcrumbs get what is left.
        let mut right = bar.right() - tf::HUD_PAD;
        if let Some(disk) = vcx.disk().filter(|d| d.total > 0) {
            let share = disk.free as f32 / disk.total as f32;
            let mut free = String::new();
            crate::format::size_human(disk.free, &mut free);
            right -= pt.text(v2(right, y), Align::Right, &tf!("fps.armor_free", free), Size::Small, dim) + 6.0;
            let g = Rect::from_min_size(v2(right - tf::GAUGE_W, y - tf::GAUGE_H / 2.0), v2(tf::GAUGE_W, tf::GAUGE_H));
            pt.rect(g, 2.0, tf::OUTLINE);
            let fill = Rect::from_min_size(g.min, v2(tf::GAUGE_W * share, tf::GAUGE_H));
            pt.rect(fill, 2.0, if share < 0.1 { tf::GAUGE_LOW } else { tf::GAUGE_OK });
            right = g.left() - 6.0;
            right -= pt.text(v2(right, y), Align::Right, t("fps.armor"), Size::Small, text) + tf::HUD_GAP;
        }
        let bytes: u64 = vcx
            .core
            .shown()
            .view()
            .iter()
            .map(|&i| vcx.core.listing().item(i))
            .filter(|it| !it.is_dir())
            .map(|it| it.size)
            .sum();
        let mut size = String::new();
        crate::format::size_human(bytes, &mut size);
        let n = vcx.core.shown().view().len();
        let depth = chain(vcx.core.folder()).len().saturating_sub(1);
        let stats = [
            tf!("fps.level", -(depth as i64)),
            tn!("common.items", n, n),
            size,
            tf!("fps.tagged", vcx.core.sel().count()),
            tf!("fps.carried", self.pack.inventory.len()),
        ];
        for s in stats.iter().rev() {
            right -= pt.text(v2(right, y), Align::Right, s, Size::Small, text) + tf::HUD_GAP;
        }
        self.paint_crumbs(vcx, pt, bar, right);
        self.paint_note(&vcx.read(), pt);
        self.paint_carried(pt, bar);
        self.paint_arms(&vcx.read(), pt, bar.top());
        if let Some((msg, at)) = &self.screen.toast
            && crate::anim::now() - at < tf::TOAST
        {
            let (fill, color, _) = self.label_colors(pt.cx);
            let anchor = v2(a.center().x, bar.top() - tf::SLOT - 2.0 * tf::SLOT_GAP);
            plate(pt, anchor, &[(msg.as_str(), Size::Body, color)], fill, true, tf::LIST_W);
        }
    }

    /// The path as breadcrumbs from the left, the front ones dropped when they do not fit before `right`.
    fn paint_crumbs(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, bar: Rect, right: f32) {
        let y = bar.center().y;
        let chain = chain(vcx.core.folder());
        let names: Vec<String> = chain.iter().map(|p| self.folder_name(p).into_owned()).collect();
        let sep = " › ";
        let sep_w = f32::from(pt.shape(sep, Size::Body, tf::PLATE_DIM).width());
        let widths: Vec<f32> =
            names.iter().map(|n| f32::from(pt.shape(n, Size::Body, tf::PLATE_TEXT).width())).collect();
        let room = right - bar.left() - 2.0 * tf::HUD_PAD;
        let mut first = 0;
        while first + 1 < names.len()
            && widths[first..].iter().sum::<f32>() + sep_w * (names.len() - first) as f32 > room
        {
            first += 1;
        }
        self.screen.hud.crumbs.clear();
        let mut x = bar.left() + tf::HUD_PAD;
        if first > 0 {
            x += pt.text(v2(x, y), Align::Left, "…", Size::Body, tf::PLATE_DIM);
        }
        for (k, name) in names.iter().enumerate().skip(first) {
            if k > first || first > 0 {
                x += pt.text(v2(x, y), Align::Left, sep, Size::Body, tf::PLATE_DIM);
            }
            let w = pt.text(v2(x, y), Align::Left, name, Size::Body, tf::PLATE_TEXT);
            let hit = Rect::from_min_max(v2(x, bar.top()), v2(x + w, bar.bottom()));
            self.screen.hud.crumbs.push((hit, chain[k].clone()));
            x += w;
        }
        if self.level.plan.wings.len() > 1 && self.level.wing > 0 {
            x += pt.text(v2(x, y), Align::Left, sep, Size::Body, tf::PLATE_DIM);
            pt.text(v2(x, y), Align::Left, &self.wing_range(&vcx.read(), self.level.wing), Size::Body, tf::WING_SIGN);
        }
    }

    /// A note in the middle of the room: still loading, why the folder could not be read (a locked room), or that
    /// it is empty.
    fn paint_note(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let note = if vcx.is_loading() {
            t("fps.loading").to_owned()
        } else if let Some(msg) = vcx.error_message() {
            tf!("fps.locked", msg)
        } else if vcx.core.shown().view().is_empty() {
            t("fps.empty_room").to_owned()
        } else {
            return;
        };
        let (fill, color, _) = self.label_colors(pt.cx);
        let at = v2(self.paint.area.center().x, self.paint.area.center().y - 3.0 * tf::LIST_ROW);
        plate(pt, at, &[(note.as_str(), Size::Body, color)], fill, true, tf::LIST_W);
    }

    /// The carried files as chips above the status bar.
    fn paint_carried(&self, pt: &mut Painter, bar: Rect) {
        if self.pack.inventory.is_empty() {
            return;
        }
        let (fill, color, dim) = self.label_colors(pt.cx);
        let y = bar.top() - tf::SLOT_GAP - tf::SLOT / 2.0;
        let mut x = bar.left() + tf::HUD_PAD;
        let label = t("fps.inventory");
        let w = f32::from(pt.shape(label, Size::Small, dim).width());
        pt.rect(Rect::from_min_size(v2(x - 4.0, y - tf::SLOT / 2.0), v2(w + 8.0, tf::SLOT)), tf::PLATE_RADIUS, fill);
        pt.text(v2(x, y), Align::Left, label, Size::Small, dim);
        x += w + 8.0 + tf::SLOT_GAP;
        const SHOWN: usize = 6;
        for path in self.pack.inventory.iter().take(SHOWN) {
            let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
            let (line, _) = pt.name_line_in(&name, Size::Small, color, tf::LABEL_MAX / 1.5);
            let w = f32::from(line.width());
            let chip = Rect::from_min_size(v2(x, y - tf::SLOT / 2.0), v2(w + 2.0 * tf::PLATE_PAD, tf::SLOT));
            pt.rect(chip, tf::PLATE_RADIUS, fill);
            pt.line(&line, x + tf::PLATE_PAD, y, Size::Small);
            x = chip.right() + tf::SLOT_GAP;
        }
        if self.pack.inventory.len() > SHOWN {
            let more = format!("+{}", self.pack.inventory.len() - SHOWN);
            pt.text(v2(x, y), Align::Left, &more, Size::Small, dim);
        }
    }

    /// The controls, until the mouse was captured once.
    pub(super) fn paint_hint(&self, pt: &mut Painter) {
        if self.screen.captured_once || !matches!(self.screen.overlay, super::Overlay::None) {
            return;
        }
        let k = |a| key_label(pt.cx, a);
        let walk =
            format!("{} {} {} {}", k(Action::Forward), k(Action::StrafeLeft), k(Action::Back), k(Action::StrafeRight));
        let lines = [
            t("fps.hint_click").to_owned(),
            tf!("fps.hint_keys", walk, k(Action::Use), k(Action::Fire), k(Action::PickUp)),
            t("fps.hint_weapons").to_owned(),
            tf!("fps.hint_more", k(Action::Automap), k(Action::Find), k(Action::Teleport), k(Action::Leave)),
        ];
        let (fill, color, dim) = self.label_colors(pt.cx);
        let refs: Vec<(&str, Size, gpui::Rgba)> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.as_str(), if i == 0 { Size::Body } else { Size::Small }, if i == 0 { color } else { dim }))
            .collect();
        let at = v2(self.paint.area.center().x, self.paint.area.center().y + 60.0);
        plate(pt, at, &refs, fill, false, tf::LIST_W);
    }

    /// A click on the status bar's breadcrumbs; returns whether it hit one.
    pub(super) fn hud_click(&mut self, vcx: &mut ViewMut<'_>, p: V2) -> bool {
        let Some((_, path)) = self.screen.hud.crumbs.iter().find(|(r, _)| r.contains(p)).cloned() else {
            return false;
        };
        if path != vcx.core.folder() {
            vcx.request(ListRequest::Navigate { path, reselect: None });
        }
        true
    }
}
