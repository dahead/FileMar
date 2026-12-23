//! What the view says about the target the character stands at: its name, large, on a plate over it (so the storey
//! above stays in sight), and in the bar under the level its type, size or entry count, its date and the keys that do
//! something with it. A way at either end says where it leads.

use super::Stage;
use super::labels::parent_name;
use crate::model::{Action, Exhibit, FileProblem, LevelEnd, OpeningKind, Spot, TILE_PX, Target};
use crate::theme as tp;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::time::Timestamp;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::explore::plate::{PlateLine, PlateSide, paint_plate};
use filemar_view::view_cx::ViewRead;
use filemar_view::view_roles::TIP_SEPARATOR;

const T: f32 = TILE_PX as f32;

impl Stage<'_> {
    /// Type, size or entry count, and date of item `item`, joined by dots.
    pub(crate) fn detail(&self, vcx: &ViewRead<'_>, item: ItemIx) -> String {
        let it = vcx.core.listing().item(item);
        let mut detail = String::new();
        filemar_view::rows::type_fallback(&vcx.core.listing().file_type(item), &mut detail);
        let mut more = String::new();
        if it.is_dir() {
            match self.watch.count(vcx, item) {
                Some(n) => more = tn!("common.items", n as usize, n),
                None if self.watch.counting() => more.push('…'),
                None => {}
            }
        } else {
            filemar_ui_base::format::size_human(it.size, &mut more);
        }
        for part in [more, date(it.modified)] {
            if !part.is_empty() {
                detail.push_str(TIP_SEPARATOR);
                detail.push_str(&part);
            }
        }
        detail
    }

    /// The end of the level whose way the character stands at.
    fn way_stood_at(&self) -> Option<LevelEnd> {
        let b = &self.player.body;
        self.course.level.way_at(b.spot()).filter(|_| b.grounded())
    }

    /// The plate with the name of the target stood at.
    pub(super) fn paint_name(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let (name, at, tall) = if let Some(placed) = self.course.at.and_then(|at| self.course.level.placed(at)) {
            if self.flights.flies(vcx, placed.item) {
                return;
            }
            let tall = self.exhibit(vcx, placed.item).height();
            (vcx.display_name(placed.item).to_owned(), placed.spot, tall)
        } else if let Some(end) = self.way_stood_at() {
            let way = self.course.level.way(end, self.player.body.y());
            (self.way_title(vcx, end), way, super::art::WAY_H as f32)
        } else {
            return;
        };
        let Spot { x, y } = at;
        let top = self.screen_at(x * T, y * T - tall);
        let a = self.paint.area;
        let half = tp::NAME_MAX.min(a.width() - 16.0) / 2.0;
        let line = [PlateLine::new(&name, Size::Map, self.prefs.plate.text)];
        let fill = gpui::Rgba { a: self.prefs.plate.fill.a.max(tp::NAME_FILL), ..self.prefs.plate.fill };
        // Kept in the picture: moved in by as much of the plate as would stick out.
        let width = f32::from(pt.name_line_in(&name, Size::Map, self.prefs.plate.text, 2.0 * half).0.width());
        let reach = width / 2.0 + 2.0 * tp::PLATE_PAD;
        let x = top.x.clamp(a.left() + reach, (a.right() - reach).max(a.left() + reach));
        paint_plate(pt, v2(x, top.y - tp::NAME_ABOVE), &line, fill, PlateSide::Above, 2.0 * half);
    }

    /// Where the way at `end` leads.
    fn way_title(&self, vcx: &ViewRead<'_>, end: LevelEnd) -> String {
        match (end, self.course.part.prev()) {
            (LevelEnd::Start, Some(prev)) => tf!("plat.back_to_part", prev.number()),
            (LevelEnd::Start, None) if vcx.core.parent(true).is_none() => t("plat.top_level_short").to_owned(),
            (LevelEnd::Start, None) => tf!("plat.up_to", parent_name(vcx)),
            (LevelEnd::End, _) => self.way_on(vcx).title(vcx),
        }
    }

    /// The bar `bar` under the level: what the target stood at is and the keys for it (`carrying`: the backpack
    /// holds files).
    pub(super) fn paint_info(&self, vcx: &ViewRead<'_>, pt: &mut Painter, bar: Rect, carrying: bool) {
        pt.rect(bar, 0.0, tp::BAR_BG);
        let k = |a| self.prefs.key_label(a);
        let (detail, keys) = match self.course.at {
            Some(at) => {
                let Some(placed) = self.course.level.placed(at) else { return };
                self.target_info(vcx, at, placed.item, carrying)
            }
            None if self.way_stood_at().is_some() => (String::new(), tf!("plat.way_hint", k(Action::Interact))),
            None => return,
        };
        let y = bar.center().y;
        let right = bar.right() - tp::HUD_PAD;
        let keys_w = pt.text(v2(right, y), Align::Right, &keys, Size::Small, tp::PLATE_DIM);
        let room = right - keys_w - tp::HUD_GAP - bar.left() - tp::HUD_PAD;
        if room > 0.0 {
            let (line, _) = pt.name_line_in(&detail, Size::Small, tp::PLATE_TEXT, room);
            pt.line(&line, bar.left() + tp::HUD_PAD, y, Size::Small);
        }
    }

    /// What target `at` with item `item` is, and the keys that do something with it.
    fn target_info(&self, vcx: &ViewRead<'_>, at: Target, item: ItemIx, carrying: bool) -> (String, String) {
        let k = |a| self.prefs.key_label(a);
        let (open, tag, pick_up) = (k(Action::Interact), k(Action::Tag), k(Action::PickUp));
        let count = match at {
            Target::File(ix) => self.course.level.object(ix).map_or(1, |o| o.count),
            Target::Folder(_) => 1,
        };
        if count > 1 {
            let mut total = String::new();
            filemar_ui_base::format::size_human(self.exhibits.stack_bytes(vcx, item), &mut total);
            let detail = tn!("plat.stack_detail", count as usize, count, total);
            return (detail, tf!("plat.stack_hint", open, tag, pick_up));
        }
        let keys = match self.exhibit(vcx, item) {
            Exhibit::Problem(FileProblem::EmptyFile | FileProblem::BrokenLink | FileProblem::Duplicate) => {
                tf!("plat.critter_hint", tag)
            }
            Exhibit::File(_) if matches!(vcx.item_place(item), Some(Place::Archive(_))) => {
                tf!("plat.archive_hint", open, tag, pick_up)
            }
            Exhibit::File(_) => tf!("plat.file_hint", open, tag, pick_up),
            Exhibit::Folder(OpeningKind::Gate) => t("plat.gate_hint").to_owned(),
            Exhibit::Folder(OpeningKind::Pipe | OpeningKind::Portal | OpeningKind::Loop) if carrying => {
                tf!("plat.folder_hint_drop", open, k(Action::Drop), tag)
            }
            Exhibit::Folder(OpeningKind::Pipe | OpeningKind::Portal | OpeningKind::Loop) => {
                tf!("plat.folder_hint", open, tag, pick_up)
            }
        };
        (self.detail(vcx, item), keys)
    }
}

/// Date `t` as shown.
fn date(t: Option<Timestamp>) -> String {
    let mut date = String::new();
    filemar_ui_base::format::date(t, &mut date);
    date
}
