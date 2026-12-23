//! The crisp text over the level, at the screen's own resolution: the signs of the ways at both ends, the folders'
//! names over their openings, the stacks' counts, and notes for a folder still loading, unreadable or empty. Text
//! sits on a plate so it reads on any background. Files' names show only at the target (its plate) and under the
//! pointer (the tooltip), so the level stays calm.

use super::Stage;
use super::prefs::Prefs;
use crate::model::{Direction, OPENING_W, PartIx, Spot, TILE_PX, WAY_UP};
use crate::theme as tp;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::place_label::PlaceLabel;
use filemar_ui_base::text::{Painter, Size};
use filemar_view::explore::plate::{Plate, PlateLine, PlateSide, paint_plate};
use filemar_view::view_cx::ViewRead;

const T: f32 = TILE_PX as f32;
/// The arrows of the ways: up to the parent folder, back to the part before and on to what comes next.
const ARROW_UP: &str = "↑";
const ARROW_BACK: &str = "←";
const ARROW_ON: &str = "→";

/// The parent folder's name, for the way up (a parent is never a saved search, which alone needs the settings to be
/// named).
pub(super) fn parent_name(vcx: &ViewRead<'_>) -> String {
    vcx.core.parent(true).map(|p| p.label(&[]).into_owned()).unwrap_or_default()
}

/// What the way on at the right end leads to: always somewhere.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum WayOn {
    /// The next part of this folder.
    Part(PartIx),
    /// The next folder beside this one.
    Folder(Place),
    /// Back to the level's start.
    Start,
}

impl WayOn {
    /// What its sign says.
    pub(super) fn name(&self, vcx: &ViewRead<'_>) -> String {
        match self {
            WayOn::Part(next) => tf!("plat.part_of", next.number(), super::parts(vcx)),
            WayOn::Folder(place) => place.label(&[]).into_owned(),
            WayOn::Start => t("plat.to_start").to_owned(),
        }
    }

    /// What the plate over it says once the character stands there.
    pub(super) fn title(&self, vcx: &ViewRead<'_>) -> String {
        match self {
            WayOn::Part(_) | WayOn::Folder(_) => tf!("plat.on_to", self.name(vcx)),
            WayOn::Start => self.name(vcx),
        }
    }
}

/// The message after the order's direction was turned to `direction`.
pub(super) fn direction_text(direction: Direction) -> &'static str {
    match direction {
        Direction::FromGround => t("plat.from_ground"),
        Direction::TowardsGround => t("plat.towards_ground"),
    }
}

impl Stage<'_> {
    /// What the way on at the right end leads to.
    pub(super) fn way_on(&self, vcx: &ViewRead<'_>) -> WayOn {
        match (self.course.part.next(vcx.core.shown().view().len()), self.watch.next_folder()) {
            (Some(next), _) => WayOn::Part(next),
            (None, Some(folder)) => WayOn::Folder(folder),
            (None, None) => WayOn::Start,
        }
    }

    /// Whether something around `x`, up to `width` tiles wide, shows in the picture.
    pub(super) fn in_view(&self, x: f32, width: f32) -> bool {
        let (left, w) = (self.camera.cam.map_or(0.0, |c| c.x), self.paint.canvas.w as f32);
        (x + width) * T >= left && (x - width) * T <= left + w
    }

    /// The ways' signs, the folders' names, the stacks' counts and the level's note.
    pub(super) fn paint_labels(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let fill = self.prefs.plate.fill;
        let a = self.paint.area;
        let course = self.course;
        // The ways at both ends.
        let up = match course.part.prev() {
            Some(prev) => tf!("plat.part_of", prev.number(), super::parts(vcx)),
            None => {
                let name = parent_name(vcx);
                if name.is_empty() { t("plat.top_level_short").to_owned() } else { name }
            }
        };
        let at = self.screen_at(WAY_UP.x * T, WAY_UP.y * T - super::art::WAY_H as f32 - 3.0);
        let arrow = if course.part.prev().is_some() { ARROW_BACK } else { ARROW_UP };
        paint_plate(
            pt,
            at,
            &[PlateLine::new(&format!("{arrow} {up}"), Size::Body, tp::WAY_UP)],
            fill,
            PlateSide::Above,
            tp::LABEL_MAX,
        );
        let (on, way_on) = (format!("{} {ARROW_ON}", self.way_on(vcx).name(vcx)), course.level.way_on());
        let at = self.screen_at(way_on.x * T, way_on.y * T - super::art::WAY_H as f32 - 3.0);
        let line = [PlateLine::new(&on, Size::Body, tp::WAY_ON)];
        paint_plate(pt, at, &line, fill, PlateSide::Above, tp::LABEL_MAX);
        // A folder's name always stands over its opening (the one stood at shows it on its own plate).
        let room = OPENING_W * T * self.paint.px - 2.0 * tp::PLATE_PAD - 2.0;
        for (target, o) in course.level.openings_by_target() {
            let hidden = self.is_at(target) || self.flights.flies(vcx, o.item);
            if room < tp::FOLDER_ROOM_MIN || hidden || !self.in_view(o.spot.x, OPENING_W) {
                continue;
            }
            let at = self.screen_at(o.spot.x * T, o.spot.y * T - super::openings::TALL - 2.0);
            let line = [PlateLine::new(vcx.display_name(o.item), Size::Small, self.prefs.plate.text)];
            paint_plate(pt, at, &line, fill, PlateSide::Above, room);
        }
        // A stack's count stands at its top left corner.
        for o in course.level.objects.iter().filter(|o| o.count > 1 && self.in_view(o.spot.x, 1.0)) {
            let half = self.exhibit(vcx, o.item).height() / 2.0;
            let Spot { x, y } = self.flights.shown(vcx, o.item, o.spot);
            paint_badge(vcx, pt, self.screen_at(x * T - half, y * T - 2.0 * half), o.count);
        }
        paint_note(vcx, pt, a, self.prefs);
    }
}

/// A stack's count badge centered on the top left corner `corner` of its object.
fn paint_badge(vcx: &ViewRead<'_>, pt: &mut Painter, corner: V2, count: u32) {
    let text = format!("×{count}");
    let line = pt.shape(&text, Size::Small, tp::WHITE);
    let w = f32::from(line.width()) + tp::PLATE_PAD * 2.0;
    let h = pt.line_height(Size::Small);
    let b = Rect::from_center_size(corner, v2(w, h));
    pt.rect(b, h / 2.0, vcx.core.palette().accent);
    pt.line(&line, b.left() + tp::PLATE_PAD, b.center().y, Size::Small);
}

/// A note in the middle of the level (`a`): still loading, why the folder could not be read, or that it is empty.
fn paint_note(vcx: &ViewRead<'_>, pt: &mut Painter, a: Rect, prefs: &Prefs) {
    let note = if vcx.is_loading() {
        t("plat.loading").to_owned()
    } else if let Some(msg) = vcx.status().error_message {
        tf!("plat.locked_level", msg)
    } else if vcx.core.shown().view().is_empty() {
        t("plat.empty_level").to_owned()
    } else {
        return;
    };
    let Plate { fill, text: color, .. } = prefs.plate;
    let at = v2(a.center().x, a.top() + a.height() * 0.3);
    paint_plate(pt, at, &[PlateLine::new(note.as_str(), Size::Body, color)], fill, PlateSide::Above, tp::LIST_W);
}
