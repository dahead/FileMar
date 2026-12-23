//! The zones' names in the level: a small light tag over the start of a zone's first platform in each section, and
//! small on the floor's edge in the tunnels. A name that finds no room is shortened, or left out where the zoom
//! leaves no room to read it.

use super::Stage;
use crate::model::{SignPlace, TILE_PX};
use crate::theme as tp;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Painter, Size};

const T: f32 = TILE_PX as f32;

impl Stage<'_> {
    /// The signs of the zones in view.
    pub(super) fn paint_signs(&self, pt: &mut Painter) {
        for sign in &self.course.level.signs {
            let width = sign.span.x1 - sign.span.x0;
            if !self.in_view(f32::midpoint(sign.span.x0, sign.span.x1), width) {
                continue;
            }
            let (label, room) = (self.watch.zones.text(sign.name), width * T * self.paint.px - 2.0 * tp::SIGN_PAD);
            if label.is_empty() || room < tp::SIGN_ROOM_MIN {
                continue;
            }
            let floor = sign.floor * T;
            match sign.place {
                SignPlace::OverFiles => {
                    let at = self.screen_at(sign.span.x0 * T, floor - super::sprites::SIZE as f32 - tp::SIGN_ABOVE);
                    let (line, _) = pt.name_line_in(label, Size::Map, tp::SIGN_TEXT, room);
                    let h = pt.line_height(Size::Map);
                    let size = v2(f32::from(line.width()) + 2.0 * tp::SIGN_PAD, h);
                    let tag = Rect::from_min_size(v2(at.x + 2.0, at.y - h), size);
                    pt.rect(tag, tp::SIGN_RADIUS, tp::SIGN_FILL);
                    pt.line(&line, tag.left() + tp::SIGN_PAD, tag.center().y, Size::Map);
                }
                SignPlace::FloorEdge => {
                    let at = self.screen_at(sign.span.x0 * T, floor + tp::FLOOR_EDGE);
                    let (line, _) = pt.name_line_in(label, Size::Small, tp::SIGN_FILL, room / 2.0);
                    pt.line(&line, at.x + tp::SIGN_PAD, at.y, Size::Small);
                }
            }
        }
    }
}
