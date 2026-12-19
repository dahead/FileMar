//! The bars over the level, every number with a meaning: along the top the path as breadcrumbs (a click goes
//! there), the part of a large folder, the folder's items and size, the tagged and the carried count and the
//! drive's free space as a gauge; along the bottom the progress strip, the zones of the whole folder spread
//! by their position with a marker where the character is (a click warps there). Above the strip the last message,
//! in the middle the controls until the character moved once. The messages word the backpack's answers (what was
//! dropped or thrown away, or why not). The panels over the level are in [`super::panels`].

use super::act::Act;
use super::backpack::{DropRefusal, Dropped};
use super::prefs::Prefs;
use super::trash::{DiscardRefusal, Thrown};
use super::{Overlay, Stage};
use crate::model::Action;
use crate::model::PartIx;
use crate::theme as tp;
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::path::Place;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::core::ItemRef;
use filemar_view::explore::breadcrumbs::Breadcrumbs;
use filemar_view::explore::panel::PanelHits;
use filemar_view::explore::plate::{Plate, PlateLine, PlateSide, paint_plate};
use filemar_view::explore::toast::Toast;
use filemar_view::explore::visited::Visited;
use filemar_view::view_cmd::WindowCmd;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_roles::TIP_SEPARATOR;
use gpui::App;
use std::fmt;

/// What only this view's panels hold: an item of the overview, the button that throws the carried files away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum OwnHit {
    Item(ItemIx),
    ThrowAway,
}

/// The clickable parts of the last frame's overlays.
#[derive(Default)]
pub(super) struct Hits {
    pub(crate) crumbs: Breadcrumbs,
    /// The progress strip and the list length it stands for.
    pub(crate) strip: Rect,
    /// The open panel's frame, rows and buttons, and the overview's items.
    pub(crate) panel: PanelHits<OwnHit>,
    /// The world map's folders.
    pub(crate) places: Vec<(Rect, Place)>,
}

/// The bell rung last: its file and when.
#[derive(Clone, Copy)]
pub(crate) struct Rang {
    pub(crate) item: ItemRef,
    pub(crate) at: f64,
}

/// What lies over the level: the HUD's hit areas, the toast, the overlay, the folders walked through (for the world
/// map), the bell rung last (its item) and when, and whether the character moved once (the controls hint is gone).
#[derive(Default)]
pub(crate) struct PlatHud {
    pub(crate) hits: Hits,
    toast: Toast,
    pub(crate) overlay: Overlay,
    pub(crate) visited: Visited,
    pub(crate) rang: Option<Rang>,
    pub(crate) moved_once: bool,
}

impl PlatHud {
    /// Shows a short message over the progress strip; one frame after its time takes it away again.
    pub(crate) fn toast(&mut self, vcx: &mut ViewMut<'_>, text: String) {
        self.toast.show(vcx, text);
    }

    /// Shows `done` as a short message, with the shortcut that undoes it.
    pub(crate) fn toast_undoable(&mut self, vcx: &mut ViewMut<'_>, done: &dyn std::fmt::Display, cx: &App) {
        let text = match vcx.host().shortcut_label(WindowCmd::Undo, cx) {
            Some(keys) => format!("{done}{TIP_SEPARATOR}{}", tf!("plat.undo_with", keys)),
            None => done.to_string(),
        };
        self.toast(vcx, text);
    }

    /// Opens a panel over the level; the same panel again closes it.
    pub(crate) fn open(&mut self, overlay: Overlay) {
        self.overlay = if self.overlay.closed_by(&overlay) { Overlay::None } else { overlay };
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
        if let Some(disk) = vcx.status().disk.filter(|d| d.total > 0) {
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
            stats.insert(0, tf!("plat.part_of", stage.course.part.number(), parts));
        }
        for s in stats.iter().rev() {
            right -= pt.text(v2(right, y), Align::Right, s, Size::Small, text) + tp::HUD_GAP;
        }
        self.hits.crumbs.paint(vcx, pt, bar, right, tp::HUD_PAD, tp::PLATE_LOOK);
        self.paint_strip(stage, vcx, pt);
        // The size legend would cover the size meters along the ground's left part: it shows only with the controls'
        // hint and the key help.
        let introducing = !self.moved_once && matches!(self.overlay, Overlay::None);
        if introducing || matches!(self.overlay, Overlay::Keys) {
            paint_legend(a, stage.prefs, pt);
        }
        if let Some(msg) = self.toast.text() {
            let Plate { fill, text: color, .. } = stage.prefs.plate;
            let anchor = v2(a.center().x, a.bottom() - tp::STRIP_HEIGHT - 10.0);
            paint_plate(pt, anchor, &[PlateLine::new(msg, Size::Body, color)], fill, PlateSide::Above, tp::LIST_W);
        }
        if introducing {
            paint_hint(a, stage.prefs, pt);
        }
    }

    /// The progress strip: the zones of the whole folder by their position, the parts' borders, and a marker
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
        for part in PartIx::all(vcx.core.shown().view().len()).skip(1) {
            let x = x_of(part.first_row().as_usize() as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.top() + 4.0), v2(1.0, tp::STRIP_HEIGHT - 8.0)), 0.0, tp::OUTLINE);
        }
        let mut free_from = f32::MIN;
        let zones = &stage.watch.zones;
        for &super::zones::ZoneStart { pos, name } in zones.starts() {
            let x = x_of(pos.as_usize() as f32);
            pt.rect(Rect::from_min_size(v2(x, strip.bottom() - 5.0), v2(1.0, 4.0)), 0.0, tp::PLATE_DIM);
            if x < free_from {
                continue;
            }
            let w = pt.text(v2(x + 2.0, y - 1.0), Align::Left, zones.text(name), Size::Small, tp::PLATE_DIM);
            free_from = x + w + tp::STRIP_GAP + 2.0;
        }
        let c = stage.course;
        let at = c.at.and_then(|k| c.level.object(k)).map(|o| o.pos);
        let here = at.or_else(|| c.house.and_then(|k| c.level.house(k)).map(|h| h.pos)).map_or_else(
            || c.part.first_row().as_usize() as f32 + c.progress_in_part(stage.player.body.x()),
            |pos| pos.as_usize() as f32,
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
        if let Some(place) = self.hits.crumbs.hit(p).cloned() {
            return Some(if Some(&place) != vcx.core.place() { Act::Navigate(place) } else { Act::None });
        }
        let strip = self.hits.strip;
        if strip.contains(p) {
            let inner = strip.shrink2(v2(tp::HUD_PAD, 0.0));
            let k = ((p.x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0);
            let pos = ((k * vcx.core.shown().view().len() as f32) as usize)
                .min(vcx.core.shown().view().len().saturating_sub(1));
            self.moved_once = true;
            return Some(Act::WarpPos(Row::new(pos)));
        }
        // The top bar takes its clicks.
        (p.y < area.top() + tp::HUD_HEIGHT).then_some(Act::None)
    }
}

/// The legend of the size classes at the bottom left of `a`, over the strip (and over the size meters there): each class's size meter (its bars
/// lit up to the class) with the sizes it stands for.
fn paint_legend(a: Rect, prefs: &Prefs, pt: &mut Painter) {
    use crate::model::SizeClass;
    use gpui::Rgba;
    let Plate { fill, text, dim } = prefs.plate;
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
    let bars = SizeClass::BARS as f32;
    let meter_w = bars * tp::LEGEND_BAR + (bars - 1.0) * tp::LEGEND_BAR_GAP;
    let inner: f32 = title_w + widths.iter().map(|w| w + meter_w + 4.0 + gap).sum::<f32>();
    let h = tp::LEGEND_BAR * bars + 2.0 * tp::PLATE_PAD;
    let r = Rect::from_min_size(
        v2(a.left() + 8.0, a.bottom() - tp::STRIP_HEIGHT - 8.0 - h),
        v2(inner + 2.0 * tp::PLATE_PAD, h),
    );
    pt.rect(r, tp::PLATE_RADIUS, fill);
    let base = r.bottom() - tp::PLATE_PAD;
    let mut x = r.left() + tp::PLATE_PAD;
    x += pt.text(v2(x, base - 6.0), Align::Left, title, Size::Small, text) + gap;
    for (class, label) in &labels {
        for k in 0..SizeClass::BARS {
            let bar_h = tp::LEGEND_BAR * (k + 1) as f32;
            let color = if k < class.lit_bars() { text } else { Rgba { a: dim.a * tp::LEGEND_UNLIT, ..dim } };
            pt.rect(Rect::from_min_size(v2(x, base - bar_h), v2(tp::LEGEND_BAR, bar_h)), 1.0, color);
            x += tp::LEGEND_BAR + tp::LEGEND_BAR_GAP;
        }
        x += 4.0 - tp::LEGEND_BAR_GAP;
        x += pt.text(v2(x, base - 6.0), Align::Left, label, Size::Small, dim) + gap;
    }
}

/// The controls in the upper middle of `a`, until the character moved once.
fn paint_hint(a: Rect, prefs: &Prefs, pt: &mut Painter) {
    let k = |a| prefs.key_label(a);
    let lines = [
        tf!("plat.hint_move", k(Action::Left), k(Action::Right), k(Action::Jump)),
        tf!("plat.hint_act", k(Action::Interact), k(Action::Tag), k(Action::PickUp), k(Action::Drop)),
        tf!("plat.hint_more", k(Action::Map), k(Action::Find), k(Action::Overview), k(Action::Leave), k(Action::Help)),
        t("plat.hint_click").to_owned(),
    ];
    let Plate { fill, text: color, dim } = prefs.plate;
    let refs: Vec<PlateLine<'_>> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            PlateLine::new(l.as_str(), if i == 0 { Size::Body } else { Size::Small }, if i == 0 { color } else { dim })
        })
        .collect();
    paint_plate(pt, v2(a.center().x, a.top() + tp::HUD_HEIGHT + 16.0), &refs, fill, PlateSide::Below, tp::LIST_W);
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
