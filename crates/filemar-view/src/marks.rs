//! The marks painted on items: the compare marks (the compare column's text, the bar at a row's edge, the badge on an
//! icon), the tag dots, and the red cross of an unreachable drive.

use filemar_core::tags::TagMask;
use filemar_fs::compare::CompareMark;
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
/// unreachable marks).
pub fn badge(painter: &mut Painter, icon: Rect, mark: Option<CompareMark>, p: &Palette) {
    let Some((mark, fill)) = mark.and_then(|k| Some((k, mark_color(k, p)?))) else { return };
    let r = (icon.width() * 0.28).clamp(5.0, 10.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.min.y + r * 0.8 };
    painter.circle_filled(c, r + 1.0, p.content);
    painter.circle_filled(c, r, fill);
    let luma = 0.299 * fill.r + 0.587 * fill.g + 0.114 * fill.b;
    let ink: Rgba = if luma > 0.6 { gpui::rgb(0x1A1A1A) } else { gpui::white().into() };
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

/// Width of the dots of `mask` (at most [`MAX_DOTS`] dots; 0 without tags).
pub fn dots_width(mask: TagMask) -> f32 {
    match mask.count_ones().min(MAX_DOTS) {
        0 => 0.0,
        n => m::TAG_DOT + (n - 1) as f32 * m::TAG_DOT_STEP,
    }
}

/// At most this many dots are drawn for an item (Finder: overlapping, the first tag on top).
const MAX_DOTS: u32 = 3;

/// Paints the dots of `mask` from `left`, centered on `cy`, each with a ring in `ring` (the background) that
/// separates the overlapping dots; returns their width.
pub fn paint_dots(painter: &mut Painter, left: f32, cy: f32, mask: TagMask, colors: &[Rgba], ring: Rgba) -> f32 {
    let mut shown = [0usize; MAX_DOTS as usize];
    let mut n = 0;
    let mut rest = mask;
    while rest != 0 && n < shown.len() {
        shown[n] = rest.trailing_zeros() as usize;
        rest &= rest - 1;
        n += 1;
    }
    let r = m::TAG_DOT / 2.0;
    for k in (0..n).rev() {
        let Some(&color) = colors.get(shown[k]) else { continue };
        let c = v2(left + r + k as f32 * m::TAG_DOT_STEP, cy);
        painter.circle_filled(c, r + 1.0, ring);
        painter.circle_filled(c, r, color);
    }
    dots_width(mask)
}

/// A small red cross at the lower right corner of the icon in `icon`.
pub fn unreachable_mark(painter: &mut Painter, icon: Rect) {
    let r = (icon.width() * 0.28).clamp(4.0, 10.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.max.y - r * 0.8 };
    painter.circle_filled(c, r, gpui::rgb(0xC42B1C));
    let d = r * 0.45;
    let white = gpui::white().into();
    painter.polyline(&[c - v2(d, d), c + v2(d, d)], 1.2, white);
    painter.polyline(&[c + v2(-d, d), c + v2(d, -d)], 1.2, white);
}
