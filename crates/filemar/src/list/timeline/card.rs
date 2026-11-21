//! The cards of the timeline: an image card shows its thumbnail (images, videos, PDFs), a document card a large
//! type icon with an extension badge, a folder card a mosaic of its first pictures (else its icon) and its count;
//! every card names its item below. A stack is its newest card in front of two cards behind, with the count.

use super::super::FileList;
use super::super::geom::{Rect, v2};
use super::super::paint::{self, IconCtx};
use super::super::text::{Align, Painter, Size, faded};
use super::super::{format, tags};
use crate::theme::scape::ScapeColors;
use crate::theme::timeline as tm;
use crate::theme::{Palette, mix};
use filemar_core::scape::class::FileClass;
use filemar_core::scape::scan::NodeKind;
use filemar_core::timeline::lane::Entry;
use gpui::Rgba;
use std::fmt::Write as _;

/// How a card is drawn.
#[derive(Clone, Copy, Default)]
pub(super) struct CardState {
    pub selected: bool,
    /// Some items of a stack are selected.
    pub partly: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    /// A drag is over this folder and would drop into it.
    pub drop_target: bool,
    /// The list is the unfocused half of a split view.
    pub inactive: bool,
}

/// What a card shows of its item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Picture,
    Document,
    Folder,
}

fn kind_of(list: &FileList, item: usize) -> Kind {
    if list.listing.item(item).is_dir() {
        return Kind::Folder;
    }
    let ext = list.listing.ext(item);
    match FileClass::of(ext) {
        FileClass::Image | FileClass::Video => Kind::Picture,
        _ if ext.eq_ignore_ascii_case("pdf") => Kind::Picture,
        _ => Kind::Document,
    }
}

/// The thumbnail size asked for an area of `size` points.
fn picture_size(size: f32) -> f32 {
    tm::PICTURE_SIZES.into_iter().find(|&s| s >= size).unwrap_or(tm::PICTURE_SIZES[tm::PICTURE_SIZES.len() - 1])
}

/// The card's fill and border; returns the fill.
fn background(pt: &mut Painter, rect: Rect, st: CardState, p: &Palette) -> Rgba {
    let base = if st.inactive && !st.drop_target { p.text } else { p.accent };
    let share = if st.inactive && !st.drop_target { 0.6 } else { 1.0 };
    let mut fill = mix(p.content, p.text, if p.dark { 0.07 } else { 0.035 });
    if st.selected || st.drop_target {
        fill = mix(fill, base, 0.22 * share);
    }
    if st.hovered || st.pressed {
        fill = mix(fill, p.text, if st.pressed { 0.08 } else { 0.04 });
    }
    pt.rect(rect, tm::CARD_RADIUS, fill);
    let (width, border) = if st.selected || st.focused || st.drop_target {
        (if st.focused { 2.0 } else { 1.5 }, faded(base, share))
    } else if st.partly {
        (1.0, faded(base, 0.7 * share))
    } else {
        (1.0, mix(p.content, p.text, 0.14))
    };
    pt.stroke(rect, tm::CARD_RADIUS, width, border);
    fill
}

/// A badge with `text` whose right edge is at `right` and top at `top`: a pill in `color`.
fn badge(pt: &mut Painter, right: f32, top: f32, text: &str, color: Rgba, text_color: Rgba) {
    let line = pt.shape(text, Size::Small, text_color);
    let w = f32::from(line.width()) + 2.0 * tm::BADGE_PAD;
    let r = Rect::from_min_size(v2(right - w, top), v2(w, tm::BADGE_HEIGHT));
    pt.rect(r, tm::BADGE_HEIGHT / 2.0, color);
    pt.line(&line, r.left() + tm::BADGE_PAD, r.center().y, Size::Small);
}

/// Paints the card of `item` in `rect`; `buf` is scratch text.
pub(super) fn item(
    list: &FileList,
    pt: &mut Painter,
    ic: &mut IconCtx,
    rect: Rect,
    item: u32,
    st: CardState,
    buf: &mut String,
) {
    let p = ic.palette;
    let i = item as usize;
    let it = *list.listing.item(i);
    let under = background(pt, rect, st, p);
    let fade = list.fade(item, &it);
    let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
    let pad = tm::CARD_PAD;
    let inner = rect.shrink2(v2(pad, pad));
    let show_text = inner.height() > 3.0 * body;
    let text_h = if show_text { body + small } else { 0.0 };
    let picture = Rect::from_min_max(inner.min, v2(inner.right(), inner.bottom() - text_h - 2.0));
    let kind = kind_of(list, i);
    let clip = rect.shrink2(v2(1.0, 1.0));
    pt.clipped(clip, |pt| match kind {
        Kind::Picture => {
            let size = picture_size(picture.width().max(picture.height()));
            paint::icon(list, pt, ic, picture, item, size, under);
        }
        Kind::Document => {
            let s = picture.width().min(picture.height()) * 0.62;
            let icon = Rect::from_center_size(picture.center(), v2(s, s));
            paint::icon(list, pt, ic, icon, item, picture_size(s), under);
            let ext = list.listing.ext(i);
            if !ext.is_empty() && rect.width() > 4.0 * tm::BADGE_HEIGHT {
                buf.clear();
                buf.extend(ext.chars().take(5).flat_map(char::to_uppercase));
                let color = ScapeColors::new(p).file(FileClass::of(ext));
                let text = if p.dark { p.content } else { gpui::white().into() };
                badge(pt, rect.right() - pad, rect.top() + pad, buf, color, text);
            }
        }
        Kind::Folder => {
            if !mosaic(list, pt, ic, picture, item) {
                let s = picture.width().min(picture.height()) * 0.7;
                let icon = Rect::from_center_size(picture.center(), v2(s, s));
                paint::icon(list, pt, ic, icon, item, picture_size(s), under);
            }
        }
    });
    let mask = list.tag_mask(item);
    if mask != 0 {
        let top = rect.top() + pad + crate::theme::metrics::TAG_DOT / 2.0;
        tags::paint_dots(pt, rect.left() + pad, top, mask, list.tag_colors(), under);
    }
    if !show_text {
        return;
    }
    let text = faded(p.text, fade);
    // Widths in steps, so a smooth zoom does not shorten every name again on every frame.
    let max = (inner.width() / 8.0).floor() * 8.0;
    let (line, _) = pt.name_line(list.display_name(i), text, max);
    let y = inner.bottom() - small - body / 2.0;
    pt.line(&line, inner.left(), y, Size::Body);
    buf.clear();
    match kind {
        Kind::Folder => {
            if let Some(n) = list.timeline_folder_count(item) {
                buf.push_str(&filemar_core::tn!("common.items", n as usize, n));
            }
        }
        _ => format::size_human(it.size, buf),
    }
    let secondary = faded(p.text_secondary, fade);
    pt.clipped(inner, |pt| {
        pt.text(v2(inner.left(), inner.bottom() - small / 2.0), Align::Left, buf, Size::Small, secondary)
    });
}

/// The first pictures of a folder as a 2×2 mosaic in `area`; returns whether it had any.
fn mosaic(list: &FileList, pt: &mut Painter, ic: &mut IconCtx, area: Rect, item: u32) -> bool {
    let Some((tree, node)) = list.timeline_folder(item) else { return false };
    let pictures = tree
        .children(node)
        .filter(|&c| matches!(tree.nodes[c as usize].kind, NodeKind::File(FileClass::Image | FileClass::Video)));
    let mut cells = [None; 4];
    for (slot, c) in cells.iter_mut().zip(pictures) {
        *slot = Some(c);
    }
    if cells[0].is_none() || !ic.thumbnails {
        return false;
    }
    let side = area.width().min(area.height());
    let square = Rect::from_center_size(area.center(), v2(side, side));
    let gap = 2.0;
    let cell = (side - gap) / 2.0;
    let folder = list.folder.join(tree.os_name(node));
    let px = (picture_size(cell) * ic.scale).round() as u32;
    let generation = list.icon_generation.0;
    let shade = mix(ic.palette.content, ic.palette.text, 0.08);
    for (k, c) in cells.iter().enumerate() {
        let r = Rect::from_min_size(
            square.min + v2((k % 2) as f32 * (cell + gap), (k / 2) as f32 * (cell + gap)),
            v2(cell, cell),
        );
        pt.rect(r, 3.0, shade);
        let Some(c) = *c else { continue };
        let size = tree.nodes[c as usize].size;
        if let Some(icon) = ic.icons.thumbnail(&folder, tree.os_name(c), (0, size), px, generation) {
            let natural = v2(icon.width as f32 / ic.scale, icon.height as f32 / ic.scale);
            let fit = (r.width() / natural.x).min(r.height() / natural.y).min(1.0);
            pt.image(Rect::from_center_size(r.center(), natural * fit), &icon.image);
        }
    }
    true
}

/// Paints the stack `entry` with its front card in `rect`: two cards behind, the newest item in front, the count.
pub(super) fn stack(
    list: &FileList,
    pt: &mut Painter,
    ic: &mut IconCtx,
    rect: Rect,
    entry: &Entry,
    st: CardState,
    buf: &mut String,
) {
    let p = ic.palette;
    for k in (1..=tm::STACK_LAYERS).rev() {
        let off = k as f32 * tm::STACK_OFFSET;
        let back = rect.translate(v2(off, -off));
        let behind = CardState { hovered: false, pressed: false, focused: false, ..st };
        background(pt, back, behind, p);
    }
    let front = list.timeline.by_time[entry.positions().end - 1];
    item(list, pt, ic, rect, front, CardState { selected: st.selected, partly: st.partly, ..st }, buf);
    buf.clear();
    let _ = write!(buf, "{}", entry.count);
    let text = if p.dark { p.content } else { gpui::white().into() };
    let off = tm::STACK_LAYERS as f32 * tm::STACK_OFFSET;
    badge(pt, rect.right() + off - 2.0, rect.top() - off - tm::BADGE_HEIGHT / 2.0 + 2.0, buf, p.accent, text);
}
