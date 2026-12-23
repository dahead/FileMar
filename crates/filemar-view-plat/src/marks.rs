//! What the user gave an item, on the edge of the floor under its symbol: the star of a favorite and the dots of its
//! tags in their colors, nothing where neither is set. For a stack they are its front file's. In a tunnel they stand
//! right of the middle, as the zone's name has the floor's edge on the left.

use super::Stage;
use crate::model::{Placed, Spot, TILE_PX, Target};
use crate::theme as tp;
use filemar_ui_base::geom::v2;
use filemar_ui_base::text::Painter;
use filemar_view::marks::{dots_width, favorite_star, paint_dots};
use filemar_view::view_cx::ViewRead;
use gpui::Rgba;

const T: f32 = TILE_PX as f32;
/// The dark ring around each mark, so it reads on any ground.
const RING: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.55 };
/// The star's radius and the space between it and the dots (window pixels).
const STAR: f32 = 6.5;
const GAP: f32 = 4.0;
/// How far right of a folder's middle its marks are centered (tiles).
const FOLDER_SHIFT: f32 = 0.75;

impl Stage<'_> {
    /// The marks of the items in view.
    pub(super) fn paint_marks(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        for (target, _) in self.course.level.objects_by_target() {
            self.paint_marks_of(vcx, pt, target, 0.0);
        }
        for (target, _) in self.course.level.openings_by_target() {
            self.paint_marks_of(vcx, pt, target, FOLDER_SHIFT);
        }
    }

    /// The marks of `target`'s item, `shift` tiles right of its middle.
    fn paint_marks_of(&self, vcx: &ViewRead<'_>, pt: &mut Painter, target: Target, shift: f32) {
        let Some(Placed { item, spot, .. }) = self.course.level.placed(target) else { return };
        if !self.in_view(spot.x, 1.0) {
            return;
        }
        let (tags, favorite) = (vcx.tag_set(item), vcx.is_favorite(item));
        if tags.is_empty() && !favorite {
            return;
        }
        let Spot { x, y } = self.flights.shown(vcx, item, spot);
        let at = self.screen_at((x + shift) * T, y * T + tp::FLOOR_EDGE);
        let dots = dots_width(tags);
        let star = if favorite { 2.0 * STAR } else { 0.0 };
        let gap = if favorite && !tags.is_empty() { GAP } else { 0.0 };
        let left = at.x - (star + gap + dots) / 2.0;
        if favorite {
            favorite_star(pt, v2(left + STAR, at.y), STAR, RING);
        }
        paint_dots(pt, left + star + gap, at.y, tags, vcx.status().tag_colors, RING);
    }
}
