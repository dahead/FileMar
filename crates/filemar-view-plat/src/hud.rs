//! The bars over the level, every number with a meaning: along the top the path as breadcrumbs (a click goes there),
//! the part of a large folder, the folder's items and size, the tagged and the carried count and the drive's free
//! space as a gauge; along the bottom the progress strip, the zones of the whole folder spread by their position with
//! a marker where the character is (a click warps there), over it the info bar about what the character stands at.
//! Above them the last message, in the middle the controls until the character moved once. The messages word the
//! backpack's answers (what was dropped or thrown away, or why not). The panels over the level are in
//! [`super::panels`].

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

/// What lies over the level: the HUD's hit areas, the toast, the overlay, the folders walked through (for the world
/// map), and whether the character moved once (the controls hint is gone).
#[derive(Default)]
pub(crate) struct PlatHud {
    pub(crate) hits: Hits,
    toast: Toast,
    pub(crate) overlay: Overlay,
    pub(crate) visited: Visited,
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
        let info = v2(a.right(), a.bottom() - tp::STRIP_HEIGHT);
        let info = Rect::from_min_max(v2(a.left(), info.y - tp::INFO_HEIGHT), info);
        stage.paint_info(vcx, pt, info, carried > 0);
        let introducing = !self.moved_once && matches!(self.overlay, Overlay::None);
        if let Some(msg) = self.toast.text() {
            let Plate { fill, text: color, .. } = stage.prefs.plate;
            let anchor = v2(a.center().x, a.bottom() - tp::BOTTOM_HEIGHT - 10.0);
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
        let x = x_of(stage.course.row_at(stage.player.body.spot()).as_usize() as f32);
        let marker = [v2(x, strip.top() + 2.0), v2(x - 5.0, strip.top() - 5.0), v2(x + 5.0, strip.top() - 5.0)];
        pt.polygon(&marker, vcx.core.palette().accent);
        pt.rect(
            Rect::from_min_size(v2(x - 1.0, strip.top()), v2(2.0, tp::STRIP_HEIGHT)),
            0.0,
            vcx.core.palette().accent,
        );
    }

    /// A click on the bars of a view over `area` (`None`: not on them): a breadcrumb goes there, the strip warps to
    /// that position.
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
        // The top bar and the info bar take their clicks.
        let on_bars = p.y < area.top() + tp::HUD_HEIGHT || p.y > area.bottom() - tp::BOTTOM_HEIGHT;
        on_bars.then_some(Act::None)
    }
}

/// The controls in the upper middle of `a`, until the character moved once.
fn paint_hint(a: Rect, prefs: &Prefs, pt: &mut Painter) {
    let k = |a| prefs.key_label(a);
    let lines = [
        tf!("plat.hint_move", k(Action::Left), k(Action::Right), k(Action::Jump)),
        tf!("plat.hint_climb", k(Action::Up), k(Action::Down)),
        tf!("plat.hint_act", k(Action::Interact), k(Action::Tag), k(Action::PickUp), k(Action::Drop)),
        t("plat.hint_click").to_owned(),
        tf!("plat.hint_more", k(Action::Map), k(Action::Find), k(Action::Overview)),
        tf!("plat.hint_help", k(Action::Help), k(Action::Leave)),
    ];
    let Plate { fill, text: color, dim } = prefs.plate;
    let refs: Vec<PlateLine<'_>> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            PlateLine::new(l.as_str(), if i == 0 { Size::Body } else { Size::Small }, if i == 0 { color } else { dim })
        })
        .collect();
    let at = v2(a.center().x, a.top() + tp::HUD_HEIGHT + tp::HINT_BELOW);
    paint_plate(pt, at, &refs, fill, PlateSide::Below, a.width() - 2.0 * tp::HINT_MARGIN);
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
