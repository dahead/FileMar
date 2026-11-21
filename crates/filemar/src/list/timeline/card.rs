//! The cards of the timeline. A file's card shows its thumbnail (images, videos, PDFs) or a large type icon with an
//! extension badge, a folder's card a mosaic of its newest pictures (with thumbnails on) or its icon and count;
//! every card names its item. A cluster lies slightly raised above the band: its period, its count, a bar of its
//! kinds and a few representative pictures (else icons). A column's "+N" is a quiet pill below its cards.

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
use filemar_core::timeline::calendar::{self, Style};
use filemar_core::timeline::layout::Block;
use filemar_core::timeline::{KINDS, Kind, Level};
use gpui::Rgba;

/// How a card is drawn.
#[derive(Clone, Copy, Default)]
pub(super) struct CardState {
    pub selected: bool,
    /// Some items of a cluster are selected.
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
enum Look {
    Picture,
    Document,
    Folder,
}

fn look_of(list: &FileList, item: usize) -> Look {
    if list.listing.item(item).is_dir() {
        return Look::Folder;
    }
    let ext = list.listing.ext(item);
    match FileClass::of(ext) {
        FileClass::Image | FileClass::Video => Look::Picture,
        _ if ext.eq_ignore_ascii_case("pdf") => Look::Picture,
        _ => Look::Document,
    }
}

/// The color of `kind` in a cluster's type bar.
pub(super) fn kind_color(kind: Kind, p: &Palette) -> Rgba {
    let c = ScapeColors::new(p);
    match kind {
        Kind::Folder => mix(p.accent, p.content, 0.25),
        Kind::Document => c.file(FileClass::Document),
        Kind::Image => c.file(FileClass::Image),
        Kind::Code => c.file(FileClass::Code),
        Kind::Media => c.file(FileClass::Video),
        Kind::Archive => c.file(FileClass::Archive),
        Kind::Other => c.file(FileClass::Other),
    }
}

/// The thumbnail size asked for an area of `size` points.
fn picture_size(size: f32) -> f32 {
    tm::PICTURE_SIZES.into_iter().find(|&s| s >= size).unwrap_or(tm::PICTURE_SIZES[tm::PICTURE_SIZES.len() - 1])
}

/// The card's fill and border; returns the fill.
fn background(pt: &mut Painter, rect: Rect, st: CardState, p: &Palette, raised: bool) -> Rgba {
    let base = if st.inactive && !st.drop_target { p.text } else { p.accent };
    let share = if st.inactive && !st.drop_target { 0.6 } else { 1.0 };
    if raised {
        pt.rect(rect.translate(v2(0.0, 2.0)), tm::CARD_RADIUS, faded(gpui::black().into(), 0.14));
    }
    let mut fill = mix(
        p.content,
        p.text,
        if raised {
            0.06
        } else if p.dark {
            0.07
        } else {
            0.035
        },
    );
    if raised && !p.dark {
        fill = mix(p.content, gpui::white().into(), 0.6);
    }
    if st.selected || st.drop_target {
        fill = mix(fill, base, 0.22 * share);
    } else if st.partly {
        fill = mix(fill, base, 0.1 * share);
    }
    if st.hovered || st.pressed {
        fill = mix(fill, p.text, if st.pressed { 0.08 } else { 0.04 });
    }
    pt.rect(rect, tm::CARD_RADIUS, fill);
    let (width, border) = if st.selected || st.focused || st.drop_target {
        (if st.focused { 2.0 } else { 1.5 }, faded(base, share))
    } else if st.partly {
        (1.5, faded(base, 0.55 * share))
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

/// An old card fading out while it glides into its successor: its frame only.
pub(super) fn ghost(pt: &mut Painter, rect: Rect, alpha: f32, p: &Palette) {
    let fill = mix(p.content, p.text, if p.dark { 0.07 } else { 0.035 });
    pt.rect(rect, tm::CARD_RADIUS, faded(fill, alpha));
    pt.stroke(rect, tm::CARD_RADIUS, 1.0, faded(mix(p.content, p.text, 0.14), alpha));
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
    let under = background(pt, rect, st, p, false);
    let fade = list.fade(item, &it);
    let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
    let pad = tm::CARD_PAD;
    let inner = rect.shrink2(v2(pad, pad));
    let show_text = inner.height() > 3.0 * body;
    let text_h = if show_text { body + small } else { 0.0 };
    let picture = Rect::from_min_max(inner.min, v2(inner.right(), inner.bottom() - text_h - 2.0));
    let look = look_of(list, i);
    pt.clipped(rect.shrink2(v2(1.0, 1.0)), |pt| match look {
        Look::Picture => {
            let size = picture_size(picture.width().max(picture.height()));
            paint::icon(list, pt, ic, picture, item, size, under);
        }
        Look::Document => {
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
        Look::Folder => {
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
    // Widths in steps, so a moving card does not shorten its name again on every frame.
    let max = (inner.width() / 8.0).floor() * 8.0;
    let (line, _) = pt.name_line(list.display_name(i), faded(p.text, fade), max);
    pt.line(&line, inner.left(), inner.bottom() - small - body / 2.0, Size::Body);
    buf.clear();
    match look {
        Look::Folder => {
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

/// The newest pictures of a folder as a 2×2 mosaic in `area` (thumbnails on); returns whether it had any.
fn mosaic(list: &FileList, pt: &mut Painter, ic: &mut IconCtx, area: Rect, item: u32) -> bool {
    if !ic.thumbnails {
        return false;
    }
    let Some((tree, node)) = list.timeline_folder(item) else { return false };
    // The scan keeps each folder's files newest first.
    let pictures = tree
        .children(node)
        .filter(|&c| matches!(tree.nodes[c as usize].kind, NodeKind::File(FileClass::Image | FileClass::Video)));
    let mut cells = [None; 4];
    for (slot, c) in cells.iter_mut().zip(pictures) {
        *slot = Some(c);
    }
    if cells[0].is_none() {
        return false;
    }
    let side = area.width().min(area.height());
    let square = Rect::from_center_size(area.center(), v2(side, side));
    let gap = 2.0;
    let cell = (side - gap) / 2.0;
    let folder = list.folder.join(tree.os_name(node));
    let px = (picture_size(cell) * ic.scale).round() as u32;
    let shade = mix(ic.palette.content, ic.palette.text, 0.08);
    for (k, c) in cells.iter().enumerate() {
        let r = Rect::from_min_size(
            square.min + v2((k % 2) as f32 * (cell + gap), (k / 2) as f32 * (cell + gap)),
            v2(cell, cell),
        );
        pt.rect(r, 3.0, shade);
        let Some(c) = *c else { continue };
        let size = tree.nodes[c as usize].size;
        if let Some(icon) = ic.icons.thumbnail(&folder, tree.os_name(c), (0, size), px, list.icon_generation.0) {
            let natural = v2(icon.width as f32 / ic.scale, icon.height as f32 / ic.scale);
            let fit = (r.width() / natural.x).min(r.height() / natural.y).min(1.0);
            pt.image(Rect::from_center_size(r.center(), natural * fit), &icon.image);
        }
    }
    true
}

/// Paints the cluster `block` (a group of `level` starting at `start`) in `rect`.
#[expect(clippy::too_many_arguments)]
pub(super) fn cluster(
    list: &FileList,
    pt: &mut Painter,
    ic: &mut IconCtx,
    rect: Rect,
    block: &Block,
    (level, start): (Level, i64),
    st: CardState,
    buf: &mut String,
) {
    let p = ic.palette;
    let under = background(pt, rect, st, p, true);
    let inner = rect.shrink2(v2(tm::CARD_PAD + 2.0, tm::CARD_PAD + 2.0));
    let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
    let g = &list.timeline.groups;
    let format = filemar_core::datetime::current();
    let ws = g.week_start.unwrap_or_else(calendar::week_start);
    calendar::label(start, level, Style::Period, &format, ws, buf);
    pt.clipped(inner, |pt| {
        let max = (inner.width() / 8.0).floor() * 8.0;
        let (line, _) = pt.name_line(buf, p.text, max);
        pt.line(&line, inner.left(), inner.top() + body / 2.0, Size::Body);
        buf.clear();
        let batch = level >= Level::Hour && block.count >= tm::BATCH_ITEMS;
        let count = block.count as usize;
        buf.push_str(&if batch {
            filemar_core::tn!("timeline.batch", count, count)
        } else {
            filemar_core::tn!("common.items", count, count)
        });
        pt.text(v2(inner.left(), inner.top() + body + small / 2.0), Align::Left, buf, Size::Small, p.text_secondary);
    });
    // The kinds as one bar of segments.
    let bar = Rect::from_min_size(v2(inner.left(), inner.top() + body + small + 6.0), v2(inner.width(), tm::TYPE_BAR));
    let counts = g.kind_counts(block.positions());
    let total = counts.iter().sum::<u32>().max(1) as f32;
    pt.rect(bar, tm::TYPE_BAR / 2.0, mix(p.content, p.text, 0.08));
    let mut x = bar.left();
    for (k, &n) in counts.iter().enumerate().take(KINDS) {
        if n == 0 {
            continue;
        }
        let w = bar.width() * n as f32 / total;
        let seg = Rect::from_min_size(v2(x, bar.top()), v2(w.max(2.0), bar.height()));
        pt.rect(seg, if w > tm::TYPE_BAR { tm::TYPE_BAR / 2.0 } else { 0.0 }, kind_color(Kind::ALL[k], p));
        x += w;
    }
    let area = Rect::from_min_max(v2(inner.left(), bar.bottom() + 8.0), inner.max);
    if area.height() > 16.0 {
        samples(list, pt, ic, area, block, under);
    }
}

/// A cluster's representative pictures (with thumbnails on), else icons of items spread over it.
fn samples(list: &FileList, pt: &mut Painter, ic: &mut IconCtx, area: Rect, block: &Block, under: Rgba) {
    let g = &list.timeline.groups;
    let mut picks = [0u32; tm::CLUSTER_PICTURES];
    let mut n = if ic.thumbnails { g.pictures(block.positions(), &mut picks) } else { 0 };
    let pictures = n > 0;
    if !pictures {
        let r = block.positions();
        n = r.len().min(tm::CLUSTER_PICTURES);
        for (k, slot) in picks.iter_mut().enumerate().take(n) {
            *slot = (r.start + r.len() * k / n.max(1)) as u32;
        }
    }
    // A row when the area is wide, else a 2×2 grid.
    let row = area.width() > 1.6 * area.height();
    let (cols, rows) = if row { (tm::CLUSTER_PICTURES, 1) } else { (2, 2) };
    let gap = 4.0;
    let cell = ((area.width() - gap * (cols - 1) as f32) / cols as f32)
        .min((area.height() - gap * (rows - 1) as f32) / rows as f32)
        .max(1.0);
    let shade = mix(ic.palette.content, ic.palette.text, 0.06);
    for (k, &pos) in picks.iter().enumerate().take(n) {
        let (cx_, cy) = ((k % cols) as f32, (k / cols) as f32);
        if cy >= rows as f32 {
            break;
        }
        let r = Rect::from_min_size(area.min + v2(cx_ * (cell + gap), cy * (cell + gap)), v2(cell, cell));
        let item = list.timeline.by_time[pos as usize];
        if pictures {
            pt.rect(r, 4.0, shade);
            pt.clipped(r, |pt| paint::icon(list, pt, ic, r, item, picture_size(cell), under));
        } else {
            let s = cell * 0.7;
            let icon = Rect::from_center_size(r.center(), v2(s, s));
            paint::icon(list, pt, ic, icon, item, picture_size(s), under);
        }
    }
}

/// A column's "+N": a quiet pill (`hovered`: a click shows the rest).
pub(super) fn more(pt: &mut Painter, rect: Rect, hidden: u32, hovered: bool, p: &Palette, buf: &mut String) {
    let fill = mix(p.content, p.text, if hovered { 0.12 } else { 0.06 });
    pt.rect(rect, rect.height() / 2.0, fill);
    buf.clear();
    buf.push_str(&filemar_core::tf!("timeline.more", hidden));
    pt.text(rect.center(), Align::Center, buf, Size::Small, if hovered { p.text } else { p.text_secondary });
}
