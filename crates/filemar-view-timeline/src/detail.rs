//! The semantic zoom of the timeline: near the largest pitch a segment with room for it shows what it stands for,
//! its icon with the name beside or below it, or, for images and videos, its thumbnail from the icon cache. Zoomed
//! out the skyline stays calm (plain blocks); only segments in view are touched, and thumbnails are asked for in a
//! few fixed sizes.

use super::Timeline;
use crate::model::StackClass;
use crate::theme as tm;
use filemar_fs::listing::ItemIx;
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Painter, Size};
use filemar_view::paint::{self, IconCtx};
use filemar_view::view_cx::ViewRead;
use gpui::Rgba;

impl Timeline {
    /// Whether the towers are wide enough for the content of their segments.
    pub(super) fn detailed(&self) -> bool {
        self.bar() >= tm::DETAIL_BAR
    }
}

/// A segment on screen: its item, the class it is stacked by, and its rectangle.
pub(super) struct Segment {
    pub(super) item: ItemIx,
    pub(super) class: StackClass,
    pub(super) rect: Rect,
}

/// The content of `segment`, which is painted in `under`.
pub(super) fn paint_segment_detail(
    vcx: &ViewRead<'_>,
    pt: &mut Painter,
    ic: &mut IconCtx,
    segment: Segment,
    under: Rgba,
) {
    let Segment { item, class, rect } = segment;
    let inner = rect.shrink2(v2(tm::DETAIL_PAD, tm::DETAIL_PAD));
    let (w, h) = (inner.width(), inner.height());
    if w.min(h) < tm::DETAIL_ICON {
        return;
    }
    if ic.thumbnails && class.is_picture() && w.min(h) >= tm::DETAIL_THUMB_MIN {
        // The smallest size that covers the segment; the icon is fitted into it.
        let side = w.min(h);
        let sizes = tm::DETAIL_THUMB_SIZES;
        let size = sizes.iter().copied().find(|&s| s >= side).unwrap_or(sizes[sizes.len() - 1]);
        paint::icon(vcx, pt, ic, inner, item, size, under);
        return;
    }
    let (icon, gap) = (tm::DETAIL_ICON, tm::DETAIL_GAP);
    let line_h = pt.line_height(Size::Body);
    let ink = under.text_on();
    let name = vcx.display_name(item);
    if w >= icon + gap + tm::DETAIL_NAME_MIN && h >= line_h.min(icon) {
        // Icon at the start, the name beside it.
        let y = inner.center().y;
        let at = Rect::from_min_size(v2(inner.left(), y - icon / 2.0), v2(icon, icon));
        paint::icon(vcx, pt, ic, at, item, icon, under);
        let (line, _) = pt.name_line(name, ink, w - icon - gap);
        pt.line(&line, at.right() + gap, y, Size::Body);
    } else if h >= icon + gap + line_h && w >= tm::DETAIL_NAME_MIN {
        // A narrow, tall segment: the icon on top, the name below it.
        let block = icon + gap + line_h;
        let top = inner.center().y - block / 2.0;
        let at = Rect::from_min_size(v2(inner.center().x - icon / 2.0, top), v2(icon, icon));
        paint::icon(vcx, pt, ic, at, item, icon, under);
        let (line, _) = pt.name_line(name, ink, w);
        let lw = f32::from(line.width());
        pt.line(&line, inner.center().x - lw / 2.0, top + icon + gap + line_h / 2.0, Size::Body);
    } else {
        let at = Rect::from_center_size(inner.center(), v2(icon, icon));
        paint::icon(vcx, pt, ic, at, item, icon, under);
    }
}
