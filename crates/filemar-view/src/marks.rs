//! The marks painted on items: the compare marks (the compare column's text, the bar at a row's edge, the badge on an
//! icon), the tag dots, a favorite's star, the red cross of an unreachable drive, and the warning sign of an entry
//! its file system lists wrongly.

use filemar_fs::compare::CompareMark;
use filemar_fs::tags::TagSet;
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::Rgba;

/// The compare column's text of a mark.
pub fn mark_text(mark: CompareMark) -> &'static str {
    filemar_i18n::t(match mark {
        CompareMark::Same => filemar_i18n::tr_mark!("list.mark_same"),
        CompareMark::OnlyHere => filemar_i18n::tr_mark!("list.mark_only_here"),
        CompareMark::Newer => filemar_i18n::tr_mark!("list.mark_newer"),
        CompareMark::Older => filemar_i18n::tr_mark!("list.mark_older"),
        CompareMark::Different => filemar_i18n::tr_mark!("list.mark_different"),
    })
}

/// Color of a compare mark (none for items that are the same).
pub fn mark_color(mark: CompareMark, p: &Palette) -> Option<Rgba> {
    match mark {
        CompareMark::Same => None,
        CompareMark::OnlyHere => Some(p.success),
        CompareMark::Newer => Some(p.accent),
        CompareMark::Older => Some(p.text_tertiary),
        CompareMark::Different => Some(p.caution),
    }
}

/// The bar at the left edge of an item that differs.
pub fn bar(painter: &mut Painter, rect: Rect, mark: Option<CompareMark>, p: &Palette) {
    let Some(color) = mark.and_then(|k| mark_color(k, p)) else { return };
    let r = Rect::from_min_max(v2(rect.left() + 1.0, rect.top() + 4.0), v2(rect.left() + 4.0, rect.bottom() - 4.0));
    painter.rect(r, m::RADIUS_CONTROL as f32 / 2.0, color);
}

/// The mark as a symbol at the upper right corner of the icon in `icon`, so it reads without telling colors
/// apart: `+` only here, an arrow up / down for newer / older, `≠` different (the lower corners hold the link and
/// unreachable marks, the upper left one a favorite's star).
pub fn badge(painter: &mut Painter, icon: Rect, mark: Option<CompareMark>, p: &Palette) {
    let Some((mark, fill)) = mark.and_then(|k| Some((k, mark_color(k, p)?))) else { return };
    let r = (icon.width() * 0.28).clamp(5.0, 10.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.min.y + r * 0.8 };
    painter.circle_filled(c, r + 1.0, p.content);
    painter.circle_filled(c, r, fill);
    let ink = fill.text_on();
    let (d, w) = (r * 0.5, (r / 4.0).max(1.2));
    match mark {
        CompareMark::Same => {}
        CompareMark::OnlyHere => {
            painter.polyline(&[c - v2(d, 0.0), c + v2(d, 0.0)], w, ink);
            painter.polyline(&[c - v2(0.0, d), c + v2(0.0, d)], w, ink);
        }
        CompareMark::Newer => {
            painter.polyline(&[c + v2(-d, d * 0.5), c - v2(0.0, d * 0.6), c + v2(d, d * 0.5)], w, ink)
        }
        CompareMark::Older => {
            painter.polyline(&[c - v2(d, d * 0.5), c + v2(0.0, d * 0.6), c + v2(d, -d * 0.5)], w, ink)
        }
        CompareMark::Different => {
            // Thin lines: three strokes in a small circle.
            let (gap, thin) = (d * 0.5, (w * 0.75).max(1.0));
            painter.polyline(&[c - v2(d, gap), c + v2(d, -gap)], thin, ink);
            painter.polyline(&[c + v2(-d, gap), c + v2(d, gap)], thin, ink);
            painter.polyline(&[c + v2(-d * 0.35, d * 1.1), c + v2(d * 0.35, -d * 1.1)], thin, ink);
        }
    }
}

/// Width of the dots of `tags` (at most [`MAX_DOTS`] dots; 0 without tags).
pub fn dots_width(tags: TagSet) -> f32 {
    match tags.len().min(MAX_DOTS) {
        0 => 0.0,
        n => m::TAG_DOT + (n - 1) as f32 * m::TAG_DOT_STEP,
    }
}

/// At most this many dots are drawn for an item (Finder: overlapping, the first tag on top).
const MAX_DOTS: usize = 3;

/// Paints the dots of `tags` from `left`, centered on `cy`, each in the color `colors` holds for its bit, with a ring
/// in `ring` (the background) that separates the overlapping dots; returns their width.
pub fn paint_dots(painter: &mut Painter, left: f32, cy: f32, tags: TagSet, colors: &[Rgba], ring: Rgba) -> f32 {
    let shown: Vec<_> = tags.iter().take(MAX_DOTS).collect();
    let r = m::TAG_DOT / 2.0;
    for (k, bit) in shown.iter().enumerate().rev() {
        let Some(&color) = colors.get(bit.position()) else { continue };
        let c = v2(left + r + k as f32 * m::TAG_DOT_STEP, cy);
        painter.circle_filled(c, r + 1.0, ring);
        painter.circle_filled(c, r, color);
    }
    dots_width(tags)
}

/// The gold of a favorite's star.
const FAVORITE: Rgba = Rgba { r: 0.96, g: 0.70, b: 0.0, a: 1.0 };

/// A favorite's star around `c` with the outer radius `r`, on a slightly larger star in `ring` (the color below, or
/// a dark one on a picture) that sets it off.
pub fn favorite_star(painter: &mut Painter, c: V2, r: f32, ring: Rgba) {
    painter.polygon(&star(c, r + 1.5), ring);
    painter.polygon(&star(c, r), FAVORITE);
}

/// The corners of a five-pointed star around `c`, its first point straight up.
fn star(c: V2, r: f32) -> [V2; 10] {
    std::array::from_fn(|k| {
        let angle = (k as f32 * 36.0 - 90.0).to_radians();
        let radius = if k % 2 == 0 { r } else { r * 0.45 };
        c + v2(angle.cos(), angle.sin()) * radius
    })
}

/// A favorite's star at the upper left corner of the icon in `icon`; `ring` is the color below the icon.
pub fn favorite_mark(painter: &mut Painter, icon: Rect, ring: Rgba) {
    let r = (icon.width() * 0.24).clamp(4.5, 9.0);
    favorite_star(painter, v2(icon.min.x + r * 0.8, icon.min.y + r * 0.8), r, ring);
}

/// A small warning sign (a triangle with an exclamation mark) at the lower right corner of the icon in `icon`: the
/// item's entry in its folder is not sound (listed twice, or its name stands for two files).
pub fn fs_error_mark(painter: &mut Painter, icon: Rect, p: &Palette) {
    let r = (icon.width() * 0.3).clamp(4.5, 11.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.max.y - r * 0.8 };
    let triangle = |r: f32| [c + v2(0.0, -r), c + v2(r, r * 0.8), c + v2(-r, r * 0.8)];
    painter.polygon(&triangle(r + 1.5), p.content);
    painter.polygon(&triangle(r), p.caution);
    let (ink, w) = (p.caution.text_on(), (r / 4.5).max(1.0));
    painter.polyline(&[c + v2(0.0, -r * 0.4), c + v2(0.0, r * 0.2)], w, ink);
    painter.polyline(&[c + v2(0.0, r * 0.45), c + v2(0.0, r * 0.6)], w, ink);
}

/// A small red cross at the lower right corner of the icon in `icon`.
pub fn unreachable_mark(painter: &mut Painter, icon: Rect) {
    let r = (icon.width() * 0.28).clamp(4.0, 10.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.max.y - r * 0.8 };
    painter.circle_filled(c, r, filemar_ui_base::color::SIGNAL_RED);
    let d = r * 0.45;
    let white = gpui::white().into();
    painter.polyline(&[c - v2(d, d), c + v2(d, d)], 1.2, white);
    painter.polyline(&[c + v2(-d, d), c + v2(d, -d)], 1.2, white);
}
