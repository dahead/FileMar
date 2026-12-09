//! The status bar along the bottom, like the games' but every number means something: the path as breadcrumbs (a
//! click goes there) with the wing, the level (how deep the folder lies), the room's items, the folder's size, the
//! tagged and the carried count, and the armor gauge (the drive's free space). Above it the carried files, the
//! weapons and the last message; at the top left the controls until the mouse was captured once.

use super::Overlay;
use super::labels::label_colors;
use super::level::Level;
use super::pack::Pack;
use super::weapons::Arms;
use crate::model::{Action, WingId};
use crate::theme as tf;
use filemar_fs::path::ItemLocation;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::explore::breadcrumbs::{self, Breadcrumbs};
use filemar_view::explore::panel::PanelHits;
use filemar_view::explore::plate::{Plate, PlateLine, PlateSide, paint_plate};
use filemar_view::explore::toast::Toast;
use filemar_view::explore::visited::Visited;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use filemar_view::view_host::ViewHost;

/// What lies over the world: the overlay, the folders walked through (for the automap), the toast, the overlays'
/// hit areas, and whether the mouse was captured once (the controls hint is gone).
#[derive(Default)]
pub(crate) struct FpsHud {
    pub(crate) overlay: Overlay,
    pub(crate) visited: Visited,
    toast: Toast,
    pub(crate) hud: Hits,
    pub(crate) captured_once: bool,
}

/// What only this view's panels hold: a door of the automap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum OwnHit {
    Door(crate::model::DoorIx),
}

/// The clickable parts of the last frame's overlays.
#[derive(Default)]
pub(crate) struct Hits {
    pub(crate) crumbs: Breadcrumbs,
    /// The open panel's frame, rows and buttons, and the automap's doors.
    pub(crate) panel: PanelHits<OwnHit>,
    /// The automap's visited folders.
    pub(crate) places: Vec<(Rect, Place)>,
}

/// The key bound to `a`, as shown to the user.
pub(crate) fn key_label(settings: &filemar_core::settings::Settings, a: Action) -> &'static str {
    super::PREFS.get(&settings.views).keys.get(a).label()
}

impl FpsHud {
    /// Shows a short message above the status bar; one frame after its time takes it away again.
    pub(crate) fn toast(&mut self, vcx: &mut ViewMut<'_>, text: String) {
        self.toast.show(vcx, text);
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
        if let Some(disk) = vcx.status().disk.filter(|d| d.total > 0) {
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
        let depth = vcx.core.place().map_or(0, Breadcrumbs::depth);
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
        let mut x = self.hud.crumbs.paint(&vcx.read(), pt, bar, right, tf::HUD_PAD, tf::PLATE_LOOK);
        if level.wing != WingId::HALL {
            x += pt.text(v2(x, y), Align::Left, breadcrumbs::SEPARATOR, Size::Body, tf::PLATE_DIM);
            pt.text(v2(x, y), Align::Left, &level.wing_range(&vcx.read(), level.wing), Size::Body, tf::WING_SIGN);
        }
        paint_note(&vcx.read(), pt, a);
        paint_carried(vcx.host(), pt, bar, pack.inventory.files());
        arms.paint_arms(&vcx.read(), pt, a, bar.top());
        if let Some(msg) = self.toast.text() {
            let Plate { fill, text: color, .. } = label_colors(vcx.host().settings(pt.cx));
            let anchor = v2(a.center().x, bar.top() - tf::SLOT - 2.0 * tf::SLOT_GAP);
            paint_plate(pt, anchor, &[PlateLine::new(msg, Size::Body, color)], fill, PlateSide::Above, tf::LIST_W);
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
        let Plate { fill, text: color, dim } = label_colors(host.settings(pt.cx));
        let refs: Vec<PlateLine<'_>> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                PlateLine::new(
                    l.as_str(),
                    if i == 0 { Size::Body } else { Size::Small },
                    if i == 0 { color } else { dim },
                )
            })
            .collect();
        let at = v2(area.center().x, area.center().y + 60.0);
        paint_plate(pt, at, &refs, fill, PlateSide::Below, tf::LIST_W);
    }

    /// A click on the status bar's breadcrumbs; returns whether it hit one.
    pub(crate) fn hud_click(&mut self, vcx: &mut ViewMut<'_>, p: V2) -> bool {
        let Some(place) = self.hud.crumbs.hit(p).cloned() else { return false };
        if Some(&place) != vcx.core.place() {
            vcx.request(ListRequest::Navigate { place, reselect: None });
        }
        true
    }
}

/// A note in the middle of `area`: still loading, why the folder could not be read (a locked room), or that
/// it is empty.
fn paint_note(vcx: &ViewRead<'_>, pt: &mut Painter, area: Rect) {
    let note = if vcx.is_loading() {
        t("fps.loading").to_owned()
    } else if let Some(msg) = vcx.status().error_message {
        tf!("fps.locked", msg)
    } else if vcx.core.shown().view().is_empty() {
        t("fps.empty_room").to_owned()
    } else {
        return;
    };
    let Plate { fill, text: color, .. } = label_colors(vcx.host().settings(pt.cx));
    let at = v2(area.center().x, area.center().y - 3.0 * tf::LIST_ROW);
    paint_plate(pt, at, &[PlateLine::new(note.as_str(), Size::Body, color)], fill, PlateSide::Above, tf::LIST_W);
}

/// The carried files as chips above the status bar.
fn paint_carried(host: &dyn ViewHost, pt: &mut Painter, bar: Rect, inventory: &[ItemLocation]) {
    if inventory.is_empty() {
        return;
    }
    let Plate { fill, text: color, dim } = label_colors(host.settings(pt.cx));
    let y = bar.top() - tf::SLOT_GAP - tf::SLOT / 2.0;
    let mut x = bar.left() + tf::HUD_PAD;
    let label = t("fps.inventory");
    let w = f32::from(pt.shape(label, Size::Small, dim).width());
    pt.rect(Rect::from_min_size(v2(x - 4.0, y - tf::SLOT / 2.0), v2(w + 8.0, tf::SLOT)), tf::PLATE_RADIUS, fill);
    pt.text(v2(x, y), Align::Left, label, Size::Small, dim);
    x += w + 8.0 + tf::SLOT_GAP;
    const SHOWN: usize = 6;
    for file in inventory.iter().take(SHOWN) {
        let name = file.name();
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
