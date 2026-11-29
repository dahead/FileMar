//! The bars over the level, every number with a meaning: along the top the path as breadcrumbs (a click goes
//! there), the part of a large folder, the folder's items and size, the tagged and the carried count and the
//! drive's free space as a gauge; along the bottom the progress strip, the sort groups of the whole folder spread
//! by their position with a marker where the character is (a click warps there). Above the strip the last message,
//! in the middle the controls until the character moved once.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::Plat;
use super::labels::plate;
use crate::list::view_cx::{ListRequest, ViewMut};
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_scenes::plat::Action;
use std::path::{Path, PathBuf};

/// The clickable parts of the last frame's overlays.
#[derive(Default)]
pub(super) struct Hits {
    pub(crate) crumbs: Vec<(Rect, PathBuf)>,
    /// The progress strip and the list length it stands for.
    pub(crate) strip: Rect,
    /// Rows and buttons of an open panel: their rectangle and what they stand for.
    pub(crate) rows: Vec<(Rect, usize)>,
    /// The open panel's frame (a click inside it keeps it open).
    pub(crate) panel: Rect,
    /// The world map's folders.
    pub(crate) places: Vec<(Rect, PathBuf)>,
}

/// The folders from the top down to `folder`.
pub(super) fn chain(folder: &Path) -> Vec<PathBuf> {
    let mut out = vec![folder.to_path_buf()];
    while out.len() < 64 {
        let last = out.last().map_or(folder, |p| p.as_path());
        let Some(parent) = filemar_fs::path::Place::parent_of(last, true, &filemar_platform::place_rules()) else {
            break;
        };
        out.push(parent);
    }
    out.reverse();
    out
}

/// The key bound to `a`, as shown to the user.
pub(super) fn key_label(cx: &gpui::App, a: Action) -> String {
    let k = Shared::get(cx).settings().plat.keys.get(a);
    match k {
        "/" | "," | "." | ";" | "-" | "=" | "[" | "]" => k.to_owned(),
        _ => {
            let mut c = k.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        }
    }
}

impl Plat {
    pub(super) fn paint_hud(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter) {
        let a = self.paint.area;
        let bar = Rect::from_min_max(a.min, v2(a.right(), a.top() + tp::HUD_HEIGHT));
        pt.rect(bar, 0.0, tp::BAR_BG);
        let y = bar.center().y;
        let (text, dim) = (tp::PLATE_TEXT, tp::PLATE_DIM);
        let mut right = bar.right() - tp::HUD_PAD;
        if let Some(disk) = vcx.disk().filter(|d| d.total > 0) {
            let share = disk.free as f32 / disk.total as f32;
            let mut free = String::new();
            crate::format::size_human(disk.free, &mut free);
            right -= pt.text(v2(right, y), Align::Right, &tf!("plat.free", free), Size::Small, dim) + 6.0;
            let g = Rect::from_min_size(v2(right - tp::GAUGE_W, y - tp::GAUGE_H / 2.0), v2(tp::GAUGE_W, tp::GAUGE_H));
            pt.rect(g, 2.0, tp::OUTLINE);
            let fill = Rect::from_min_size(g.min, v2(tp::GAUGE_W * share, tp::GAUGE_H));
            pt.rect(fill, 2.0, if share < 0.1 { tp::GAUGE_LOW } else { tp::GAUGE_OK });
            right = g.left() - tp::HUD_GAP;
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
        let mut stats = vec![
            tn!("common.items", n, n),
            size,
            tf!("plat.tagged", vcx.core.sel().count()),
            tf!("plat.carried", self.pack.carried.len()),
        ];
        if self.parts(&vcx.read()) > 1 {
            stats.insert(0, tf!("plat.part_of", self.course.part + 1, self.parts(&vcx.read())));
        }
        for s in stats.iter().rev() {
            right -= pt.text(v2(right, y), Align::Right, s, Size::Small, text) + tp::HUD_GAP;
        }
        self.paint_crumbs(vcx, pt, bar, right);
        self.paint_strip(vcx, pt);
        self.paint_legend(pt);
        if let Some((msg, at)) = &self.screen.toast
            && crate::anim::now() - at < tp::TOAST
        {
            let (fill, color, _) = self.label_colors(pt.cx);
            let anchor = v2(a.center().x, a.bottom() - tp::STRIP_HEIGHT - 10.0);
            plate(pt, anchor, &[(msg.as_str(), Size::Body, color)], fill, true, tp::LIST_W);
        }
    }

    /// The path as breadcrumbs from the left, the front ones dropped when they do not fit before `right`.
    fn paint_crumbs(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, bar: Rect, right: f32) {
        let y = bar.center().y;
        let chain = chain(vcx.core.folder());
        let names: Vec<String> = chain.iter().map(|p| self.folder_name(p).into_owned()).collect();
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
        self.screen.hits.crumbs.clear();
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
            self.screen.hits.crumbs.push((hit, chain[k].clone()));
            x += w;
        }
    }

    /// The progress strip: the sort groups of the whole folder by their position, the parts' borders, and a marker
    /// where the character is.
    fn paint_strip(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter) {
        let a = self.paint.area;
        let strip = Rect::from_min_max(v2(a.left(), a.bottom() - tp::STRIP_HEIGHT), a.max);
        pt.rect(strip, 0.0, tp::BAR_BG);
        self.screen.hits.strip = strip;
        let n = vcx.core.shown().view().len().max(1) as f32;
        let inner = strip.shrink2(v2(tp::HUD_PAD, 0.0));
        let x_of = |pos: f32| inner.left() + inner.width() * (pos / n).clamp(0.0, 1.0);
        let y = strip.center().y;
        for p in 1..self.parts(&vcx.read()) {
            let x = x_of((p * filemar_scenes::plat::PART_ITEMS) as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.top() + 4.0), v2(1.0, tp::STRIP_HEIGHT - 8.0)), 0.0, tp::OUTLINE);
        }
        let mut free_from = f32::MIN;
        for k in 0..self.watch.groups.len() {
            let (pos, sign) = self.watch.groups[k];
            let x = x_of(pos as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.bottom() - 5.0), v2(1.0, 4.0)), 0.0, tp::PLATE_DIM);
            if x < free_from {
                continue;
            }
            let label = self.sign_text(&vcx.read(), sign);
            let w = pt.text(v2(x + 2.0, y - 1.0), Align::Left, &label, Size::Small, tp::PLATE_DIM);
            free_from = x + w + tp::STRIP_GAP + 2.0;
        }
        let at = self.course.at.and_then(|k| self.course.level.objects.get(k)).map(|o| o.pos);
        let here =
            at.or_else(|| self.course.house.and_then(|k| self.course.level.houses.get(k)).map(|h| h.pos)).map_or_else(
                || (self.course.part * filemar_scenes::plat::PART_ITEMS) as f32 + self.progress_in_part(),
                |pos| pos as f32,
            );
        let x = x_of(here);
        let marker = [v2(x, strip.top() + 2.0), v2(x - 5.0, strip.top() - 5.0), v2(x + 5.0, strip.top() - 5.0)];
        pt.polygon(&marker, vcx.core.palette().accent);
        pt.rect(
            Rect::from_min_size(v2(x - 1.0, strip.top()), v2(2.0, tp::STRIP_HEIGHT)),
            0.0,
            vcx.core.palette().accent,
        );
    }

    /// The legend of the size classes at the bottom left, over the strip: a bar as high as each class's pedestal
    /// with the sizes it stands for.
    fn paint_legend(&self, pt: &mut Painter) {
        use filemar_scenes::plat::{CLASS_LIMITS, TOP_CLASS};
        let a = self.paint.area;
        let (fill, text, dim) = self.label_colors(pt.cx);
        let mut labels: Vec<String> = Vec::with_capacity(TOP_CLASS as usize + 1);
        let mut size = String::new();
        for (k, &limit) in CLASS_LIMITS.iter().enumerate() {
            crate::format::size_human(limit, &mut size);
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
    fn progress_in_part(&self) -> f32 {
        let l = &self.course.level;
        let x = self.player.body.x();
        (l.objects.partition_point(|o| o.x < x) + l.houses.partition_point(|h| h.x < x)) as f32
    }

    /// The controls, until the character moved once.
    pub(super) fn paint_hint(&self, pt: &mut Painter) {
        if self.screen.moved_once || !matches!(self.screen.overlay, super::Overlay::None) {
            return;
        }
        let k = |a| key_label(pt.cx, a);
        let lines = [
            tf!("plat.hint_move", k(Action::Left), k(Action::Right), k(Action::Jump)),
            tf!("plat.hint_act", k(Action::Interact), k(Action::Tag), k(Action::PickUp), k(Action::Drop)),
            tf!("plat.hint_more", k(Action::Map), k(Action::Find), k(Action::Overview), k(Action::Leave)),
            t("plat.hint_click").to_owned(),
        ];
        let (fill, color, dim) = self.label_colors(pt.cx);
        let refs: Vec<(&str, Size, gpui::Rgba)> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.as_str(), if i == 0 { Size::Body } else { Size::Small }, if i == 0 { color } else { dim }))
            .collect();
        let a = self.paint.area;
        plate(pt, v2(a.center().x, a.top() + tp::HUD_HEIGHT + 16.0), &refs, fill, false, tp::LIST_W);
    }

    /// A click on the bars: a breadcrumb goes there, the strip warps to that position; returns whether it hit.
    pub(super) fn hud_click(&mut self, vcx: &mut ViewMut<'_>, p: V2, cx: &mut gpui::Context<FileList>) -> bool {
        if let Some((_, path)) = self.screen.hits.crumbs.iter().find(|(r, _)| r.contains(p)).cloned() {
            if path != vcx.core.folder() {
                vcx.request(ListRequest::Navigate { path, reselect: None });
            }
            return true;
        }
        let strip = self.screen.hits.strip;
        if strip.contains(p) {
            let inner = strip.shrink2(v2(tp::HUD_PAD, 0.0));
            let k = ((p.x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0);
            let pos = ((k * vcx.core.shown().view().len() as f32) as usize)
                .min(vcx.core.shown().view().len().saturating_sub(1));
            self.warp_to_pos(vcx, pos, cx);
            self.screen.moved_once = true;
            cx.notify();
            return true;
        }
        let a = self.paint.area;
        p.y < a.top() + tp::HUD_HEIGHT
    }
}
