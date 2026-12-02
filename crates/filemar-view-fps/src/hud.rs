//! The status bar along the bottom, like the games' but every number means something: the path as breadcrumbs (a
//! click goes there) with the wing, the level (how deep the folder lies), the room's items, the folder's size, the
//! tagged and the carried count, and the armor gauge (the drive's free space). Above it the carried files, the
//! weapons and the last message; at the top left the controls until the mouse was captured once.

use super::Overlay;
use super::labels::{label_colors, plate};
use super::level::Level;
use super::pack::Pack;
use super::weapons::Arms;
use crate::theme as tf;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_scenes::fps::Action;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use filemar_view::view_host::ViewHost;
use filemar_view::view_parts;
use std::path::{Path, PathBuf};

/// What lies over the world: the overlay, the folders walked through (for the automap), the toast, the overlays'
/// hit areas, and whether the mouse was captured once (the controls hint is gone).
#[derive(Default)]
pub(crate) struct FpsHud {
    pub(crate) overlay: Overlay,
    pub(crate) visited: Vec<PathBuf>,
    toast: Option<(String, f64)>,
    pub(crate) hud: Hits,
    pub(crate) captured_once: bool,
}

/// The clickable parts of the last frame's overlays.
#[derive(Default)]
pub(crate) struct Hits {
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
pub(crate) fn key_label(settings: &filemar_core::settings::Settings, a: Action) -> String {
    let prefs = super::PREFS.get(&settings.views);
    let k = prefs.keys.get(a);
    match k {
        "/" | "," | "." | ";" | "-" | "=" | "[" | "]" => k.to_owned(),
        _ => {
            let mut c = k.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        }
    }
}

impl FpsHud {
    /// Shows a short message above the status bar; one frame after its time takes it away again.
    pub(crate) fn toast(&mut self, vcx: &mut ViewMut<'_>, text: String) {
        self.toast = Some((text, filemar_ui_base::anim::now()));
        vcx.repaint_after(std::time::Duration::from_secs_f64(tf::TOAST));
    }

    /// Remembers `folder` as walked through (for the automap).
    pub(crate) fn visit(&mut self, folder: &Path) {
        let v = &mut self.visited;
        if !v.iter().any(|p| p == folder) {
            v.push(folder.to_path_buf());
            if v.len() > tf::VISITED_MAX {
                v.remove(0);
            }
        }
    }

    /// The status bar along the bottom of `area` with what stands above it.
    pub(crate) fn paint_hud(
        &mut self,
        vcx: &mut ViewMut<'_>,
        pt: &mut Painter,
        a: Rect,
        level: &Level,
        pack: &Pack,
        arms: &Arms,
    ) {
        let bar = Rect::from_min_max(v2(a.left(), a.bottom() - tf::HUD_HEIGHT), a.max);
        pt.rect(bar, 0.0, tf::HUD_BG);
        let y = bar.center().y;
        let (text, dim) = (tf::PLATE_TEXT, tf::PLATE_DIM);
        // Right side first: the breadcrumbs get what is left.
        let mut right = bar.right() - tf::HUD_PAD;
        if let Some(disk) = vcx.disk().filter(|d| d.total > 0) {
            let share = disk.free as f32 / disk.total as f32;
            let mut free = String::new();
            filemar_ui_base::format::size_human(disk.free, &mut free);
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
        filemar_ui_base::format::size_human(bytes, &mut size);
        let n = vcx.core.shown().view().len();
        let depth = chain(vcx.core.folder()).len().saturating_sub(1);
        let stats = [
            tf!("fps.level", -(depth as i64)),
            tn!("common.items", n, n),
            size,
            tf!("fps.tagged", vcx.core.sel().count()),
            tf!("fps.carried", pack.inventory.len()),
        ];
        for s in stats.iter().rev() {
            right -= pt.text(v2(right, y), Align::Right, s, Size::Small, text) + tf::HUD_GAP;
        }
        self.paint_crumbs(vcx, pt, bar, right, level);
        paint_note(&vcx.read(), pt, a);
        paint_carried(vcx.host(), pt, bar, &pack.inventory);
        arms.paint_arms(&vcx.read(), pt, a, bar.top());
        if let Some((msg, at)) = &self.toast
            && filemar_ui_base::anim::now() - at < tf::TOAST
        {
            let (fill, color, _) = label_colors(vcx.host().settings(pt.cx));
            let anchor = v2(a.center().x, bar.top() - tf::SLOT - 2.0 * tf::SLOT_GAP);
            plate(pt, anchor, &[(msg.as_str(), Size::Body, color)], fill, true, tf::LIST_W);
        }
    }

    /// The path as breadcrumbs from the left, the front ones dropped when they do not fit before `right`.
    fn paint_crumbs(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, bar: Rect, right: f32, level: &Level) {
        let y = bar.center().y;
        let chain = chain(vcx.core.folder());
        let names: Vec<String> = chain.iter().map(|p| view_parts::place_name(p).into_owned()).collect();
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
        self.hud.crumbs.clear();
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
            self.hud.crumbs.push((hit, chain[k].clone()));
            x += w;
        }
        if level.plan.wings.len() > 1 && level.wing > 0 {
            x += pt.text(v2(x, y), Align::Left, sep, Size::Body, tf::PLATE_DIM);
            pt.text(v2(x, y), Align::Left, &level.wing_range(&vcx.read(), level.wing), Size::Body, tf::WING_SIGN);
        }
    }

    /// The controls in `area`, until the mouse was captured once.
    pub(crate) fn paint_hint(&self, host: &dyn ViewHost, pt: &mut Painter, area: Rect) {
        if self.captured_once || !matches!(self.overlay, Overlay::None) {
            return;
        }
        let k = |a| key_label(host.settings(pt.cx), a);
        let walk =
            format!("{} {} {} {}", k(Action::Forward), k(Action::StrafeLeft), k(Action::Back), k(Action::StrafeRight));
        let lines = [
            t("fps.hint_click").to_owned(),
            tf!("fps.hint_keys", walk, k(Action::Use), k(Action::Fire), k(Action::PickUp)),
            t("fps.hint_weapons").to_owned(),
            tf!("fps.hint_more", k(Action::Automap), k(Action::Find), k(Action::Teleport), k(Action::Leave)),
        ];
        let (fill, color, dim) = label_colors(host.settings(pt.cx));
        let refs: Vec<(&str, Size, gpui::Rgba)> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.as_str(), if i == 0 { Size::Body } else { Size::Small }, if i == 0 { color } else { dim }))
            .collect();
        let at = v2(area.center().x, area.center().y + 60.0);
        plate(pt, at, &refs, fill, false, tf::LIST_W);
    }

    /// A click on the status bar's breadcrumbs; returns whether it hit one.
    pub(crate) fn hud_click(&mut self, vcx: &mut ViewMut<'_>, p: V2) -> bool {
        let Some((_, path)) = self.hud.crumbs.iter().find(|(r, _)| r.contains(p)).cloned() else {
            return false;
        };
        if path != vcx.core.folder() {
            vcx.request(ListRequest::Navigate { path, reselect: None });
        }
        true
    }
}

/// A note in the middle of `area`: still loading, why the folder could not be read (a locked room), or that
/// it is empty.
fn paint_note(vcx: &ViewRead<'_>, pt: &mut Painter, area: Rect) {
    let note = if vcx.is_loading() {
        t("fps.loading").to_owned()
    } else if let Some(msg) = vcx.error_message() {
        tf!("fps.locked", msg)
    } else if vcx.core.shown().view().is_empty() {
        t("fps.empty_room").to_owned()
    } else {
        return;
    };
    let (fill, color, _) = label_colors(vcx.host().settings(pt.cx));
    let at = v2(area.center().x, area.center().y - 3.0 * tf::LIST_ROW);
    plate(pt, at, &[(note.as_str(), Size::Body, color)], fill, true, tf::LIST_W);
}

/// The carried files as chips above the status bar.
fn paint_carried(host: &dyn ViewHost, pt: &mut Painter, bar: Rect, inventory: &[PathBuf]) {
    if inventory.is_empty() {
        return;
    }
    let (fill, color, dim) = label_colors(host.settings(pt.cx));
    let y = bar.top() - tf::SLOT_GAP - tf::SLOT / 2.0;
    let mut x = bar.left() + tf::HUD_PAD;
    let label = t("fps.inventory");
    let w = f32::from(pt.shape(label, Size::Small, dim).width());
    pt.rect(Rect::from_min_size(v2(x - 4.0, y - tf::SLOT / 2.0), v2(w + 8.0, tf::SLOT)), tf::PLATE_RADIUS, fill);
    pt.text(v2(x, y), Align::Left, label, Size::Small, dim);
    x += w + 8.0 + tf::SLOT_GAP;
    const SHOWN: usize = 6;
    for path in inventory.iter().take(SHOWN) {
        let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let (line, _) = pt.name_line_in(&name, Size::Small, color, tf::LABEL_MAX / 1.5);
        let w = f32::from(line.width());
        let chip = Rect::from_min_size(v2(x, y - tf::SLOT / 2.0), v2(w + 2.0 * tf::PLATE_PAD, tf::SLOT));
        pt.rect(chip, tf::PLATE_RADIUS, fill);
        pt.line(&line, x + tf::PLATE_PAD, y, Size::Small);
        x = chip.right() + tf::SLOT_GAP;
    }
    if inventory.len() > SHOWN {
        let more = format!("+{}", inventory.len() - SHOWN);
        pt.text(v2(x, y), Align::Left, &more, Size::Small, dim);
    }
}
