//! Rows of the details view: icon and name, then one cell per shown column.

use super::canvas::Frame;
use super::geom::{Rect, v2};
use super::paint::{self, IconCtx, ItemState};
use super::text::{Align, Painter, Size, faded};
use super::{FileList, annotations};
use crate::format;
use crate::icons::Icons;
use crate::theme::metrics as m;
use filemar_core::settings::Column;
use filemar_fs::listing::ItemIx;

/// Smallest zoomed icon of the details and list views that shows thumbnails.
pub(super) const THUMBNAIL_MIN: f32 = 32.0;

/// Paints the visible rows; `stripes`: every other row is shaded (the setting "alternating row colors").
pub(super) fn paint(
    list: &mut FileList,
    painter: &mut Painter,
    frame: &Frame,
    ic: &mut IconCtx,
    icon_size: f32,
    stripes: bool,
) {
    let p = ic.palette;
    let stripe = paint::stripe(p);
    let cols = std::mem::take(&mut list.views.classic.header.cols);
    let cloud = list.annotations.places_mut().is_cloud(list.core.folder());
    let rows = frame.layout.visible(frame.viewport, list.core.shown().view().len());
    for row in rows.clone() {
        let item = list.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        let st: ItemState = list.item_state(item, row);
        // Counted from the row's group, so every group starts with a plain row.
        let start = list.grouping.group_start(row);
        let striped = stripes && (row - start) % 2 == 1;
        if striped {
            painter.rect(rect, 0.0, stripe);
        }
        let under = paint::background(painter, rect.shrink2(v2(0.0, 1.0)), st, p);
        let under = if striped && under == p.content { stripe } else { under };
        super::annotations::bar(
            painter,
            rect,
            list.annotations.compare().mark(list.core.content().index_stamp(), item),
            p,
        );
        let it = *list.core.listing().item(item);
        let fade = list.fade(item, &it);
        for &(c, x, w) in &cols {
            let cell = Rect::from_min_size(v2(rect.left() + x, rect.top()), v2(w, rect.height()));
            let clip = cell.shrink2(v2(1.0, 0.0)).intersect(frame.clip);
            if !clip.is_positive() {
                continue;
            }
            let cy = cell.center().y;
            match c {
                Column::Name => {
                    let icon = Rect::from_center_size(
                        v2(cell.left() + m::CELL_PAD + icon_size / 2.0, cy),
                        v2(icon_size, icon_size),
                    );
                    painter.clipped(clip, |pt| paint::icon(&list.view_read(), pt, ic, icon, item, icon_size, under));
                    let x0 = icon.right() + m::ICON_GAP;
                    let max = cell.right() - m::CELL_PAD - x0;
                    let mask = list.tag_mask(item);
                    let dots = if mask == 0 { 0.0 } else { annotations::dots_width(mask) + m::TAG_GAP };
                    let name = list.display_name(item);
                    let (line, short) = painter.name_line(name, faded(p.text, fade), (max - dots).max(0.0));
                    if short && st.hovered {
                        let size = v2(f32::from(line.width()), rect.height());
                        let tip = Rect::from_min_size(v2(x0, rect.top()), size);
                        list.core.pointer_mut().tip = Some((tip, list.core.content().item_ref(item)));
                    }
                    painter.clipped(clip, |pt| pt.line(&line, x0, cy, Size::Body));
                    if mask != 0 {
                        let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                        let colors = list.tag_colors();
                        painter.clipped(clip, |pt| annotations::paint_dots(pt, left, cy, mask, colors, under));
                    }
                }
                Column::Tags => {
                    let mask = list.tag_mask(item);
                    if mask != 0 {
                        let left = cell.left() + m::CELL_PAD;
                        let colors = list.tag_colors();
                        let w = painter.clipped(clip, |pt| annotations::paint_dots(pt, left, cy, mask, colors, under));
                        list.tag_names_into_buf(mask);
                        let text = std::mem::take(&mut list.buf);
                        let color = faded(p.text_secondary, fade);
                        let pos = v2(left + w + m::TAG_GAP, cy);
                        painter.clipped(clip, |pt| pt.text(pos, Align::Left, &text, Size::Body, color));
                        list.buf = text;
                    }
                }
                Column::Status => {
                    if cloud {
                        painter.clipped(clip, |pt| paint::cloud_status(pt, cell.center(), &it, p));
                    }
                }
                _ => {
                    let right = cell_text(list, ic.icons, c, item, &it);
                    if list.buf.is_empty() {
                        continue;
                    }
                    let color = faded(p.text_secondary, fade);
                    let (pos, align) = if right {
                        (v2(cell.right() - m::CELL_PAD, cy), Align::Right)
                    } else {
                        (v2(cell.left() + m::CELL_PAD, cy), Align::Left)
                    };
                    let text = std::mem::take(&mut list.buf);
                    painter.clipped(clip, |pt| pt.text(pos, align, &text, Size::Body, color));
                    list.buf = text;
                }
            }
        }
    }
    list.views.classic.header.cols = cols;
    list.request_media(rows);
}

/// Formats the text of column `c` into `list.buf`; returns true for right-aligned columns.
fn cell_text(
    list: &mut FileList,
    icons: &mut Icons,
    c: Column,
    item: ItemIx,
    it: &filemar_fs::listing::FileItem,
) -> bool {
    let buf = &mut list.buf;
    match c {
        Column::Modified => format::date(it.modified, buf),
        Column::Created => format::date(it.created, buf),
        Column::Accessed => format::date(list.core.listing().accessed(item), buf),
        Column::Changed => format::date(list.core.listing().changed(item), buf),
        Column::Size => {
            if it.is_dir() && !list.info().folder_size_known(item) {
                list.buf.clear();
            } else {
                format::size_kb(it.size, &mut list.buf);
            }
            return true;
        }
        Column::Type => {
            let ext = list.core.listing().ext(item);
            buf.clear();
            match icons.type_name(ext, it.is_dir()) {
                Some(name) => buf.push_str(name),
                None => type_fallback(ext, it.is_dir(), buf),
            }
        }
        Column::Attributes => format::attributes(it, buf),
        Column::Folder => {
            let mut text = std::mem::take(&mut list.buf);
            list.result_folder(item, &mut text);
            list.buf = text;
        }
        Column::Match => {
            let mut text = std::mem::take(&mut list.buf);
            text.clear();
            text.push_str(list.result_match(item));
            list.buf = text;
        }
        Column::Dimensions => {
            let dimensions =
                list.annotations.facts().media(list.core.content().index_stamp(), item).and_then(|m| m.dimensions);
            list.buf.clear();
            if let Some((w, h)) = dimensions {
                use std::fmt::Write as _;
                let _ = write!(list.buf, "{w} × {h}");
            }
        }
        Column::Duration => {
            let duration =
                list.annotations.facts().media(list.core.content().index_stamp(), item).and_then(|m| m.duration);
            list.buf.clear();
            if let Some(seconds) = duration {
                filemar_fs::usage::format_duration(seconds, &mut list.buf);
            }
            return true;
        }
        Column::Compare => {
            let text = list
                .annotations
                .compare()
                .mark(list.core.content().index_stamp(), item)
                .map(super::annotations::mark_text);
            list.buf.clear();
            list.buf.extend(text);
        }
        Column::Hash => {
            let mut text = std::mem::take(&mut list.buf);
            list.compared_hash(item, &mut text);
            list.buf = text;
        }
        Column::Checksum => {
            let mut text = std::mem::take(&mut list.buf);
            list.compared_checksum(item, &mut text);
            list.buf = text;
        }
        Column::Name | Column::Status | Column::Tags => buf.clear(),
    }
    false
}

/// Type text until (or if) the system names it: "Folder", "TXT File", "File".
pub(super) fn type_fallback(ext: &str, dir: bool, out: &mut String) {
    if dir {
        out.push_str(filemar_i18n::t("list.folder"));
    } else if ext.is_empty() {
        out.push_str(filemar_i18n::t("common.file"));
    } else {
        out.extend(ext.chars().flat_map(char::to_uppercase));
        out.push_str(filemar_i18n::t("list.file_suffix"));
    }
}
