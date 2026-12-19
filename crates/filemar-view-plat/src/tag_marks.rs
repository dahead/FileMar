//! The dots of the items' tags in their colors at the top right of each file (a stack: its front file) and of
//! each house's walls, as every list view shows them, also for the highlighted target whose name the bubble shows instead.

use super::Stage;
use crate::model::{GROUND, TILE_PX};
use filemar_fs::listing::ItemIx;
use filemar_ui_base::geom::V2;
use filemar_ui_base::text::Painter;
use filemar_view::view_cx::ViewRead;
use gpui::Rgba;

const T: f32 = TILE_PX as f32;
/// The dark ring around each dot, so it reads on any picture and ground.
const RING: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.55 };
/// How far inside the object's or roof's top right corner the dots sit (window pixels).
const INSET: f32 = 2.0;

impl Stage<'_> {
    /// The tag dots of the files and houses in view.
    pub(super) fn paint_tag_marks(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let (cam_x, w) = (self.camera.cam.map_or(0.0, |c| c.x), self.paint.canvas.w as f32);
        let visible = |x0: f32, x1: f32| x1 >= cam_x && x0 <= cam_x + w;
        let level = &self.course.level;
        for o in &level.objects {
            let h = self.exhibit(vcx, o.item).height();
            let (x, y) = (o.x * T, GROUND * T);
            if visible(x - h / 2.0, x + h / 2.0) {
                self.paint_dots_at(vcx, pt, o.item, self.screen_at(x + h / 2.0, y - h));
            }
        }
        for h in &level.houses {
            if visible(h.x0 * T, h.x1 * T) {
                let corner = self.wall_corner(vcx, h);
                self.paint_dots_at(vcx, pt, h.item, self.screen_at(corner.x, corner.y));
            }
        }
    }

    /// The dots of `item`'s tags ending at the top right corner `corner` (window coordinates).
    fn paint_dots_at(&self, vcx: &ViewRead<'_>, pt: &mut Painter, item: ItemIx, corner: V2) {
        let tags = vcx.tag_set(item);
        if tags.is_empty() {
            return;
        }
        let r = filemar_ui_base::theme::metrics::TAG_DOT / 2.0;
        let left = corner.x - INSET - filemar_view::marks::dots_width(tags);
        filemar_view::marks::paint_dots(pt, left, corner.y + INSET + r, tags, vcx.status().tag_colors, RING);
    }
}
