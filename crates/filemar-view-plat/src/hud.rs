//! The bars over the level, every number with a meaning: along the top the path as breadcrumbs (a click goes
//! there), the part of a large folder, the folder's items and size, the tagged and the carried count and the
//! drive's free space as a gauge; along the bottom the progress strip, the sort groups of the whole folder spread
//! by their position with a marker where the character is (a click warps there). Above the strip the last message,
//! in the middle the controls until the character moved once. The messages word the backpack's answers (what was
//! dropped or thrown away, or why not). The panels over the level are in [`super::panels`].

use super::act::Act;
use super::backpack::{DropRefusal, Dropped};
use super::labels::{label_colors, plate, sign_text};
use super::trash::{DiscardRefusal, Thrown};
use super::{Overlay, Stage};
use crate::model::Action;
use crate::theme as tp;
use filemar_fs::path::Place;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::core::ItemRef;
use filemar_view::view_cmd::WindowCmd;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::ViewHost;
use filemar_view::view_parts;
use gpui::App;
use std::fmt;

/// The clickable parts of the last frame's overlays.
#[derive(Default)]
pub(super) struct Hits {
    pub(crate) crumbs: Vec<(Rect, Place)>,
    /// The progress strip and the list length it stands for.
    pub(crate) strip: Rect,
    /// Rows and buttons of an open panel: their rectangle and what they stand for.
    pub(crate) rows: Vec<(Rect, usize)>,
    /// The open panel's frame (a click inside it keeps it open).
    pub(crate) panel: Rect,
    /// The world map's folders.
    pub(crate) places: Vec<(Rect, Place)>,
}

/// The places from the top down to `place`.
pub(super) fn chain(place: &Place) -> Vec<Place> {
    let mut out = vec![place.clone()];
    while out.len() < 64 {
        let Some(parent) = out.last().and_then(|p| p.parent(true)) else { break };
        out.push(parent);
    }
    out.reverse();
    out
}

/// The key bound to `a`, as shown to the user.
pub(super) fn key_label(settings: &filemar_core::settings::Settings, a: Action) -> String {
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
/// What lies over the level: the HUD's hit areas, the toast, the overlay, the folders walked through (for the world
/// map), the bell rung last (its item) and when, and whether the character moved once (the controls hint is gone).
#[derive(Default)]
pub(crate) struct PlatHud {
    pub(crate) hits: Hits,
    toast: Option<(String, f64)>,
    pub(crate) overlay: Overlay,
    pub(crate) visited: Vec<Place>,
    pub(crate) rang: Option<(ItemRef, f64)>,
    pub(crate) moved_once: bool,
}

impl PlatHud {
    /// Shows a short message over the progress strip; one frame after its time takes it away again.
    pub(crate) fn toast(&mut self, vcx: &mut ViewMut<'_>, text: String) {
        self.toast = Some((text, filemar_ui_base::anim::now()));
        vcx.repaint_after(std::time::Duration::from_secs_f64(tp::TOAST));
    }

    /// Shows `done` as a short message, with the shortcut that undoes it.
    pub(crate) fn toast_undoable(&mut self, vcx: &mut ViewMut<'_>, done: &dyn std::fmt::Display, cx: &App) {
        let text = match vcx.host().shortcut_label(WindowCmd::Undo, cx) {
            Some(keys) => format!("{done}  ·  {}", tf!("plat.undo_with", keys)),
            None => done.to_string(),
        };
        self.toast(vcx, text);
    }

    /// Remembers `folder` as walked through (for the world map).
    pub(crate) fn visit(&mut self, folder: &Place) {
        let v = &mut self.visited;
        if !v.iter().any(|p| p == folder) {
            v.push(folder.clone());
            if v.len() > tp::VISITED_MAX {
                v.remove(0);
            }
        }
    }

    /// Opens a panel over the level; the same panel again closes it.
    pub(crate) fn open(&mut self, overlay: Overlay) {
        let same = std::mem::discriminant(&overlay) == std::mem::discriminant(&self.overlay)
            && !matches!(overlay, Overlay::List(_));
        self.overlay = if same { Overlay::None } else { overlay };
    }

    /// The bars over the level of `stage` (`carried`: the files in the backpack), the last message and the controls
    /// hint.
    pub(crate) fn paint_hud(&mut self, stage: &Stage<'_>, vcx: &ViewRead<'_>, pt: &mut Painter, carried: usize) {
        let a = stage.paint.area;
        let bar = Rect::from_min_max(a.min, v2(a.right(), a.top() + tp::HUD_HEIGHT));
        pt.rect(bar, 0.0, tp::BAR_BG);
        let y = bar.center().y;
        let (text, dim) = (tp::PLATE_TEXT, tp::PLATE_DIM);
        let mut right = bar.right() - tp::HUD_PAD;
        if let Some(disk) = vcx.disk().filter(|d| d.total > 0) {
            let share = disk.free as f32 / disk.total as f32;
            let mut free = String::new();
            filemar_ui_base::format::size_human(disk.free, &mut free);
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
        filemar_ui_base::format::size_human(bytes, &mut size);
        let n = vcx.core.shown().view().len();
        let mut stats = vec![
            tn!("common.items", n, n),
            size,
            tf!("plat.tagged", vcx.core.sel().count()),
            tf!("plat.carried", carried),
        ];
        let parts = super::parts(vcx);
        if parts > 1 {
            stats.insert(0, tf!("plat.part_of", stage.course.part + 1, parts));
        }
        for s in stats.iter().rev() {
            right -= pt.text(v2(right, y), Align::Right, s, Size::Small, text) + tp::HUD_GAP;
        }
        self.paint_crumbs(vcx, pt, bar, right);
        self.paint_strip(stage, vcx, pt);
        paint_legend(a, vcx.host(), pt);
        if let Some((msg, at)) = &self.toast
            && filemar_ui_base::anim::now() - at < tp::TOAST
        {
            let (fill, color, _) = label_colors(vcx.host().settings(pt.cx));
            let anchor = v2(a.center().x, a.bottom() - tp::STRIP_HEIGHT - 10.0);
            plate(pt, anchor, &[(msg.as_str(), Size::Body, color)], fill, true, tp::LIST_W);
        }
        if !self.moved_once && matches!(self.overlay, Overlay::None) {
            paint_hint(a, vcx.host(), pt);
        }
    }

    /// The path as breadcrumbs from the left, the front ones dropped when they do not fit before `right`.
    fn paint_crumbs(&mut self, vcx: &ViewRead<'_>, pt: &mut Painter, bar: Rect, right: f32) {
        let y = bar.center().y;
        let chain = vcx.core.place().map(chain).unwrap_or_default();
        let names: Vec<String> =
            chain.iter().map(|p| view_parts::place_name(p, vcx.host(), pt.cx).into_owned()).collect();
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
        self.hits.crumbs.clear();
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
            self.hits.crumbs.push((hit, chain[k].clone()));
            x += w;
        }
    }

    /// The progress strip: the sort groups of the whole folder by their position, the parts' borders, and a marker
    /// where the character is.
    fn paint_strip(&mut self, stage: &Stage<'_>, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let a = stage.paint.area;
        let strip = Rect::from_min_max(v2(a.left(), a.bottom() - tp::STRIP_HEIGHT), a.max);
        pt.rect(strip, 0.0, tp::BAR_BG);
        self.hits.strip = strip;
        let n = vcx.core.shown().view().len().max(1) as f32;
        let inner = strip.shrink2(v2(tp::HUD_PAD, 0.0));
        let x_of = |pos: f32| inner.left() + inner.width() * (pos / n).clamp(0.0, 1.0);
        let y = strip.center().y;
        for p in 1..super::parts(vcx) {
            let x = x_of((p * crate::model::PART_ITEMS) as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.top() + 4.0), v2(1.0, tp::STRIP_HEIGHT - 8.0)), 0.0, tp::OUTLINE);
        }
        let mut free_from = f32::MIN;
        for &(pos, sign) in &stage.watch.groups {
            let x = x_of(pos as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.bottom() - 5.0), v2(1.0, 4.0)), 0.0, tp::PLATE_DIM);
            if x < free_from {
                continue;
            }
            let label = sign_text(vcx, sign);
            let w = pt.text(v2(x + 2.0, y - 1.0), Align::Left, &label, Size::Small, tp::PLATE_DIM);
            free_from = x + w + tp::STRIP_GAP + 2.0;
        }
        let c = stage.course;
        let at = c.at.and_then(|k| c.level.objects.get(k)).map(|o| o.pos);
        let here = at.or_else(|| c.house.and_then(|k| c.level.houses.get(k)).map(|h| h.pos)).map_or_else(
            || (c.part * crate::model::PART_ITEMS) as f32 + c.progress_in_part(stage.player.body.x()),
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

    /// A click on the bars of a view over `area` (`None`: not on them): a breadcrumb goes there, the strip warps to that position.
    pub(crate) fn hud_click(&mut self, vcx: &ViewRead<'_>, p: V2, area: Rect) -> Option<Act> {
        if let Some((_, place)) = self.hits.crumbs.iter().find(|(r, _)| r.contains(p)).cloned() {
            return Some(if Some(&place) != vcx.core.place() { Act::Navigate(place) } else { Act::None });
        }
        let strip = self.hits.strip;
        if strip.contains(p) {
            let inner = strip.shrink2(v2(tp::HUD_PAD, 0.0));
            let k = ((p.x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0);
            let pos = ((k * vcx.core.shown().view().len() as f32) as usize)
                .min(vcx.core.shown().view().len().saturating_sub(1));
            self.moved_once = true;
            return Some(Act::WarpPos(pos));
        }
        // The top bar takes its clicks.
        (p.y < area.top() + tp::HUD_HEIGHT).then_some(Act::None)
    }
}

/// The legend of the size classes at the bottom left of `a`, over the strip: a bar as high as each class's
/// pedestal with the sizes it stands for.
fn paint_legend(a: Rect, host: &dyn ViewHost, pt: &mut Painter) {
    use crate::model::SizeClass;
    let (fill, text, dim) = label_colors(host.settings(pt.cx));
    let mut size = String::new();
    let mut label = |class: SizeClass| match class.upper_bound() {
        Some(end) => {
            filemar_ui_base::format::size_human(end, &mut size);
            tf!("plat.size_below", size)
        }
        None => {
            filemar_ui_base::format::size_human(class.lower_bound(), &mut size);
            tf!("plat.size_from", size)
        }
    };
    let labels: Vec<(SizeClass, String)> = SizeClass::ALL.into_iter().map(|c| (c, label(c))).collect();
    let title = t("plat.size_legend");
    let gap = tp::LEGEND_GAP;
    let widths: Vec<f32> = labels.iter().map(|(_, l)| f32::from(pt.shape(l, Size::Small, dim).width())).collect();
    let title_w = f32::from(pt.shape(title, Size::Small, text).width());
    let inner: f32 = title_w + widths.iter().map(|w| w + tp::LEGEND_BAR + 4.0 + gap).sum::<f32>();
    let h = tp::LEGEND_BAR * (SizeClass::Huge.pedestal_height() + 1.0) + 2.0 * tp::PLATE_PAD;
    let r = Rect::from_min_size(
        v2(a.left() + 8.0, a.bottom() - tp::STRIP_HEIGHT - 8.0 - h),
        v2(inner + 2.0 * tp::PLATE_PAD, h),
    );
    pt.rect(r, tp::PLATE_RADIUS, fill);
    let base = r.bottom() - tp::PLATE_PAD;
    let mut x = r.left() + tp::PLATE_PAD;
    x += pt.text(v2(x, base - 6.0), Align::Left, title, Size::Small, text) + gap;
    for (class, label) in &labels {
        let bar_h = tp::LEGEND_BAR * (class.pedestal_height() + 1.0);
        pt.rect(Rect::from_min_size(v2(x, base - bar_h), v2(tp::LEGEND_BAR, bar_h)), 1.0, dim);
        x += tp::LEGEND_BAR + 4.0;
        x += pt.text(v2(x, base - 6.0), Align::Left, label, Size::Small, dim) + gap;
    }
}

/// The controls in the upper middle of `a`, until the character moved once.
fn paint_hint(a: Rect, host: &dyn ViewHost, pt: &mut Painter) {
    let k = |a| key_label(host.settings(pt.cx), a);
    let lines = [
        tf!("plat.hint_move", k(Action::Left), k(Action::Right), k(Action::Jump)),
        tf!("plat.hint_act", k(Action::Interact), k(Action::Tag), k(Action::PickUp), k(Action::Drop)),
        tf!("plat.hint_more", k(Action::Map), k(Action::Find), k(Action::Overview), k(Action::Leave)),
        t("plat.hint_click").to_owned(),
    ];
    let (fill, color, dim) = label_colors(host.settings(pt.cx));
    let refs: Vec<(&str, Size, gpui::Rgba)> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| (l.as_str(), if i == 0 { Size::Body } else { Size::Small }, if i == 0 { color } else { dim }))
        .collect();
    plate(pt, v2(a.center().x, a.top() + tp::HUD_HEIGHT + 16.0), &refs, fill, false, tp::LIST_W);
}

impl fmt::Display for Dropped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.count;
        let text = match (&self.into, self.mode) {
            (Some(name), TransferMode::Copy) => tn!("plat.dropped_into_copy", n, n, name),
            (Some(name), TransferMode::Move) => tn!("plat.dropped_into_move", n, n, name),
            (None, TransferMode::Copy) => tn!("plat.dropped_copy", n, n),
            (None, TransferMode::Move) => tn!("plat.dropped_move", n, n),
        };
        f.write_str(&text)
    }
}

impl fmt::Display for DropRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DropRefusal::Empty => f.write_str(t("plat.backpack_empty")),
            DropRefusal::NotHere => f.write_str(t("plat.cannot_drop_here")),
            DropRefusal::Locked(name) => f.write_str(&tf!("plat.locked_gate", name)),
        }
    }
}

impl fmt::Display for Thrown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&tn!("plat.thrown_away", self.count, self.count))
    }
}

impl fmt::Display for DiscardRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DiscardRefusal::Nothing => t("plat.nothing_to_throw_away"),
            DiscardRefusal::NoTrash | DiscardRefusal::Archive => t("plat.no_trash_here"),
            DiscardRefusal::TooLarge => t("plat.too_large_for_trash"),
        })
    }
}
