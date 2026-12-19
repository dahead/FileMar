//! The zones' banners on the back wall: each zone's name, large and calm on a faint band, high over the houses'
//! roofs (as high as the bars over the level leave room for). A banner moves slower than the camera, like the near
//! background layer, but stays within its zone and on screen while the zone is in view, so the zone the character
//! walks through always shows its name; a zone too narrow for its name shows it shortened.

use super::Stage;
use crate::model::{GROUND, HOUSE_TALL, Span, TERRACE, TILE_PX, ZoneName};
use crate::theme as tp;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Painter, Size};
use gpui::Rgba;

const T: f32 = TILE_PX as f32;

impl Stage<'_> {
    /// The banners of the zones in view.
    pub(super) fn paint_banners(&self, pt: &mut Painter) {
        let a = self.paint.area;
        let names = &self.watch.zones;
        let text = self.prefs.plate.text;
        let fill = self.prefs.plate.fill;
        let fill = Rgba { a: fill.a * tp::BANNER_FILL, ..fill };
        let band_h = pt.line_height(Size::Banner) + 2.0 * tp::BANNER_PAD.y;
        let y = self.banner_y(band_h);
        let pace = if self.prefs.motion.transitions_off() { 1.0 } else { tp::BANNER_PARALLAX };
        for (zone, span) in self.course.level.zone_spans() {
            if zone.name == ZoneName::None {
                continue;
            }
            let (x0, x1) = (self.screen_at(span.x0 * T, 0.0).x, self.screen_at(span.x1 * T, 0.0).x);
            if x1 <= a.left() || x0 >= a.right() {
                continue;
            }
            let inset = tp::BANNER_PAD.x + tp::BANNER_MARGIN;
            let room = x1 - x0 - 2.0 * inset;
            let label = names.text(zone.name);
            if label.is_empty() || room <= 0.0 {
                continue;
            }
            let (line, _) = pt.name_line_in(label, Size::Banner, text, room);
            let w = f32::from(line.width()) + 2.0 * tp::BANNER_PAD.x;
            let x = banner_x(Span { x0, x1 }, (a.left(), a.right()), w, pace, a.center().x);
            pt.rect(Rect::from_center_size(v2(x, y), v2(w, band_h)), tp::BANNER_RADIUS, fill);
            pt.line(&line, x - w / 2.0 + tp::BANNER_PAD.x, y, Size::Banner);
        }
    }

    /// The middle height of a banner `band_h` high: halfway between the bar over the level and the tallest roof, or
    /// right under the bar where there is no room above the roofs.
    fn banner_y(&self, band_h: f32) -> f32 {
        let bar = self.paint.area.top() + tp::HUD_HEIGHT;
        let roof = self.screen_at(0.0, (GROUND - TERRACE - HOUSE_TALL) * T).y;
        let lowest = bar + tp::BANNER_MARGIN + band_h / 2.0;
        f32::midpoint(bar, roof).max(lowest)
    }
}

/// The middle of a banner `w` wide over a zone shown from `zone.x0` to `zone.x1` in a view from `left` to `right`
/// whose middle is `mid` (window pixels): where the zone's middle is, moved toward the view's middle as far as the
/// banner's `pace` against the camera says, then kept on screen and within the zone (the zone wins). A zone
/// narrower than the banner holds it in its middle.
fn banner_x(zone: Span, (left, right): (f32, f32), w: f32, pace: f32, mid: f32) -> f32 {
    let half = w / 2.0 + tp::BANNER_MARGIN;
    let center = f32::midpoint(zone.x0, zone.x1);
    let (lo, hi) = (zone.x0 + half, zone.x1 - half);
    if lo > hi {
        return center;
    }
    let drifted = mid + (center - mid) * pace;
    let on_screen = if left + half <= right - half { drifted.clamp(left + half, right - half) } else { drifted };
    on_screen.clamp(lo, hi)
}
