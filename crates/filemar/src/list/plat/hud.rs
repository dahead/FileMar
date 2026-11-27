//! The bars over the level, every number with a meaning: along the top the path as breadcrumbs (a click goes
//! there), the part of a large folder, the folder's items and size, the tagged and the carried count and the
//! drive's free space as a gauge; along the bottom the progress strip, the sort groups of the whole folder spread
//! by their position with a marker where the character is (a click warps there). Above the strip the last message,
//! in the middle the controls until the character moved once.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::labels::plate;
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_core::i18n::t;
use filemar_core::plat::settings::Action;
use filemar_core::{tf, tn};
use std::path::{Path, PathBuf};

/// The clickable parts of the last frame's overlays.
#[derive(Default)]
pub(super) struct Hits {
    pub crumbs: Vec<(Rect, PathBuf)>,
    /// The progress strip and the list length it stands for.
    pub strip: Rect,
    /// Rows and buttons of an open panel: their rectangle and what they stand for.
    pub rows: Vec<(Rect, usize)>,
    /// The open panel's frame (a click inside it keeps it open).
    pub panel: Rect,
    /// The world map's folders.
    pub places: Vec<(Rect, PathBuf)>,
}

/// The folders from the top down to `folder`.
pub(super) fn chain(folder: &Path) -> Vec<PathBuf> {
    let mut out = vec![folder.to_path_buf()];
    while out.len() < 64 {
        let last = out.last().map_or(folder, |p| p.as_path());
        let Some(parent) = filemar_core::virtual_folder::parent(last, true) else { break };
        out.push(parent);
    }
    out.reverse();
    out
}

/// The key bound to `a`, as shown to the user.
pub(super) fn key_label(cx: &gpui::App, a: Action) -> String {
    let k = Shared::get(cx).settings.plat.keys.get(a);
    match k {
        "/" | "," | "." | ";" | "-" | "=" | "[" | "]" => k.to_owned(),
        _ => {
            let mut c = k.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        }
    }
}

impl FileList {
    pub(super) fn plat_paint_hud(&mut self, pt: &mut Painter) {
        let a = self.views.plat.area;
        let bar = Rect::from_min_max(a.min, v2(a.right(), a.top() + tp::HUD_HEIGHT));
        pt.rect(bar, 0.0, tp::BAR_BG);
        let y = bar.center().y;
        let (text, dim) = (tp::PLATE_TEXT, tp::PLATE_DIM);
        let mut right = bar.right() - tp::HUD_PAD;
        if let Some(disk) = self.disk.filter(|d| d.total > 0) {
            let share = disk.free as f32 / disk.total as f32;
            let mut free = String::new();
            super::super::format::size_human(disk.free, &mut free);
            right -= pt.text(v2(right, y), Align::Right, &tf!("plat.free", free), Size::Small, dim) + 6.0;
            let g = Rect::from_min_size(v2(right - tp::GAUGE_W, y - tp::GAUGE_H / 2.0), v2(tp::GAUGE_W, tp::GAUGE_H));
            pt.rect(g, 2.0, tp::OUTLINE);
            let fill = Rect::from_min_size(g.min, v2(tp::GAUGE_W * share, tp::GAUGE_H));
            pt.rect(fill, 2.0, if share < 0.1 { tp::GAUGE_LOW } else { tp::GAUGE_OK });
            right = g.left() - tp::HUD_GAP;
        }
        let bytes: u64 = self
            .core
            .view
            .iter()
            .map(|&i| self.core.listing.item(i as usize))
            .filter(|it| !it.is_dir())
            .map(|it| it.size)
            .sum();
        let mut size = String::new();
        super::super::format::size_human(bytes, &mut size);
        let n = self.core.view.len();
        let mut stats = vec![
            tn!("common.items", n, n),
            size,
            tf!("plat.tagged", self.core.sel.count()),
            tf!("plat.carried", self.views.plat.backpack.len()),
        ];
        if self.plat_parts() > 1 {
            stats.insert(0, tf!("plat.part_of", self.views.plat.part + 1, self.plat_parts()));
        }
        for s in stats.iter().rev() {
            right -= pt.text(v2(right, y), Align::Right, s, Size::Small, text) + tp::HUD_GAP;
        }
        self.plat_paint_crumbs(pt, bar, right);
        self.plat_paint_strip(pt);
        self.plat_paint_legend(pt);
        if let Some((msg, at)) = &self.views.plat.toast
            && crate::anim::now() - at < tp::TOAST
        {
            let (fill, color, _) = self.plat_label_colors(pt.cx);
            let anchor = v2(a.center().x, a.bottom() - tp::STRIP_HEIGHT - 10.0);
            plate(pt, anchor, &[(msg.as_str(), Size::Body, color)], fill, true, tp::LIST_W);
        }
    }

    /// The path as breadcrumbs from the left, the front ones dropped when they do not fit before `right`.
    fn plat_paint_crumbs(&mut self, pt: &mut Painter, bar: Rect, right: f32) {
        let y = bar.center().y;
        let chain = chain(&self.core.folder);
        let names: Vec<String> = chain.iter().map(|p| self.plat_folder_name(p)).collect();
        let sep = " › ";
        let sep_w = f32::from(pt.shape(sep, Size::Body, tp::PLATE_DIM).width());
        let widths: Vec<f32> =
            names.iter().map(|n| f32::from(pt.shape(n, Size::Body, tp::PLATE_TEXT).width())).collect();
        let room = right - bar.left() - 2.0 * tp::HUD_PAD;
        let mut first = 0;
        while first + 1 < names.len()
            && widths[first..].iter().sum::<f32>() + sep_w * (names.len() - first) as f32 > room
        {
            first += 1;
        }
        self.views.plat.hud.crumbs.clear();
        let mut x = bar.left() + tp::HUD_PAD;
        if first > 0 {
            x += pt.text(v2(x, y), Align::Left, "…", Size::Body, tp::PLATE_DIM);
        }
        for (k, name) in names.iter().enumerate().skip(first) {
            if k > first || first > 0 {
                x += pt.text(v2(x, y), Align::Left, sep, Size::Body, tp::PLATE_DIM);
            }
            let w = pt.text(v2(x, y), Align::Left, name, Size::Body, tp::PLATE_TEXT);
            let hit = Rect::from_min_max(v2(x, bar.top()), v2(x + w, bar.bottom()));
            self.views.plat.hud.crumbs.push((hit, chain[k].clone()));
            x += w;
        }
    }

    /// The progress strip: the sort groups of the whole folder by their position, the parts' borders, and a marker
    /// where the character is.
    fn plat_paint_strip(&mut self, pt: &mut Painter) {
        let a = self.views.plat.area;
        let strip = Rect::from_min_max(v2(a.left(), a.bottom() - tp::STRIP_HEIGHT), a.max);
        pt.rect(strip, 0.0, tp::BAR_BG);
        self.views.plat.hud.strip = strip;
        let n = self.core.view.len().max(1) as f32;
        let inner = strip.shrink2(v2(tp::HUD_PAD, 0.0));
        let x_of = |pos: f32| inner.left() + inner.width() * (pos / n).clamp(0.0, 1.0);
        let y = strip.center().y;
        for p in 1..self.plat_parts() {
            let x = x_of((p * filemar_core::plat::level::PART_ITEMS) as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.top() + 4.0), v2(1.0, tp::STRIP_HEIGHT - 8.0)), 0.0, tp::OUTLINE);
        }
        let mut free_from = f32::MIN;
        for k in 0..self.views.plat.groups.len() {
            let (pos, sign) = self.views.plat.groups[k];
            let x = x_of(pos as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.bottom() - 5.0), v2(1.0, 4.0)), 0.0, tp::PLATE_DIM);
            if x < free_from {
                continue;
            }
            let label = self.plat_sign_text(sign);
            let w = pt.text(v2(x + 2.0, y - 1.0), Align::Left, &label, Size::Small, tp::PLATE_DIM);
            free_from = x + w + tp::STRIP_GAP + 2.0;
        }
        let at = self.views.plat.at.and_then(|k| self.views.plat.level.objects.get(k)).map(|o| o.pos);
        let here = at
            .or_else(|| self.views.plat.house.and_then(|k| self.views.plat.level.houses.get(k)).map(|h| h.pos))
            .map_or_else(
                || (self.views.plat.part * filemar_core::plat::level::PART_ITEMS) as f32 + self.plat_progress_in_part(),
                |pos| pos as f32,
            );
        let x = x_of(here);
        let marker = [v2(x, strip.top() + 2.0), v2(x - 5.0, strip.top() - 5.0), v2(x + 5.0, strip.top() - 5.0)];
        pt.polygon(&marker, self.core.palette.accent);
        pt.rect(
            Rect::from_min_size(v2(x - 1.0, strip.top()), v2(2.0, tp::STRIP_HEIGHT)),
            0.0,
            self.core.palette.accent,
        );
    }

    /// The legend of the size classes at the bottom left, over the strip: a bar as high as each class's pedestal
    /// with the sizes it stands for.
    fn plat_paint_legend(&self, pt: &mut Painter) {
        use filemar_core::plat::terrain::{CLASS_LIMITS, TOP_CLASS};
        let a = self.views.plat.area;
        let (fill, text, dim) = self.plat_label_colors(pt.cx);
        let mut labels: Vec<String> = Vec::with_capacity(TOP_CLASS as usize + 1);
        let mut size = String::new();
        for (k, &limit) in CLASS_LIMITS.iter().enumerate() {
            super::super::format::size_human(limit, &mut size);
            labels.push(tf!("plat.size_below", size));
            if k + 1 == CLASS_LIMITS.len() {
                labels.push(tf!("plat.size_from", size));
            }
        }
        let title = t("plat.size_legend");
        let gap = tp::LEGEND_GAP;
        let widths: Vec<f32> = labels.iter().map(|l| f32::from(pt.shape(l, Size::Small, dim).width())).collect();
        let title_w = f32::from(pt.shape(title, Size::Small, text).width());
        let inner: f32 = title_w + widths.iter().map(|w| w + tp::LEGEND_BAR + 4.0 + gap).sum::<f32>();
        let h = tp::LEGEND_BAR * (TOP_CLASS as f32 + 1.0) + 2.0 * tp::PLATE_PAD;
        let r = Rect::from_min_size(
            v2(a.left() + 8.0, a.bottom() - tp::STRIP_HEIGHT - 8.0 - h),
            v2(inner + 2.0 * tp::PLATE_PAD, h),
        );
        pt.rect(r, tp::PLATE_RADIUS, fill);
        let base = r.bottom() - tp::PLATE_PAD;
        let mut x = r.left() + tp::PLATE_PAD;
        x += pt.text(v2(x, base - 6.0), Align::Left, title, Size::Small, text) + gap;
        for (k, label) in labels.iter().enumerate() {
            let bar_h = tp::LEGEND_BAR * (k as f32 + 1.0);
            pt.rect(Rect::from_min_size(v2(x, base - bar_h), v2(tp::LEGEND_BAR, bar_h)), 1.0, dim);
            x += tp::LEGEND_BAR + 4.0;
            x += pt.text(v2(x, base - 6.0), Align::Left, label, Size::Small, dim) + gap;
        }
    }

    /// How many items into the shown part the character is, by the files and houses left of it.
    fn plat_progress_in_part(&self) -> f32 {
        let l = &self.views.plat.level;
        let x = self.views.plat.body.x;
        (l.objects.partition_point(|o| o.x < x) + l.houses.partition_point(|h| h.x < x)) as f32
    }

    /// The controls, until the character moved once.
    pub(super) fn plat_paint_hint(&self, pt: &mut Painter) {
        if self.views.plat.moved_once || !matches!(self.views.plat.overlay, super::Overlay::None) {
            return;
        }
        let k = |a| key_label(pt.cx, a);
        let lines = [
            tf!("plat.hint_move", k(Action::Left), k(Action::Right), k(Action::Jump)),
            tf!("plat.hint_act", k(Action::Interact), k(Action::Tag), k(Action::PickUp), k(Action::Drop)),
            tf!("plat.hint_more", k(Action::Map), k(Action::Find), k(Action::Overview), k(Action::Leave)),
            t("plat.hint_click").to_owned(),
        ];
        let (fill, color, dim) = self.plat_label_colors(pt.cx);
        let refs: Vec<(&str, Size, gpui::Rgba)> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.as_str(), if i == 0 { Size::Body } else { Size::Small }, if i == 0 { color } else { dim }))
            .collect();
        let a = self.views.plat.area;
        plate(pt, v2(a.center().x, a.top() + tp::HUD_HEIGHT + 16.0), &refs, fill, false, tp::LIST_W);
    }

    /// A click on the bars: a breadcrumb goes there, the strip warps to that position; returns whether it hit.
    pub(super) fn plat_hud_click(&mut self, p: V2, cx: &mut gpui::Context<Self>) -> bool {
        if let Some((_, path)) = self.views.plat.hud.crumbs.iter().find(|(r, _)| r.contains(p)).cloned() {
            if path != self.core.folder {
                self.navigate(path, cx);
            }
            return true;
        }
        let strip = self.views.plat.hud.strip;
        if strip.contains(p) {
            let inner = strip.shrink2(v2(tp::HUD_PAD, 0.0));
            let k = ((p.x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0);
            let pos = ((k * self.core.view.len() as f32) as usize).min(self.core.view.len().saturating_sub(1));
            self.plat_warp_to_pos(pos, cx);
            self.views.plat.moved_once = true;
            cx.notify();
            return true;
        }
        let a = self.views.plat.area;
        p.y < a.top() + tp::HUD_HEIGHT
    }
}
