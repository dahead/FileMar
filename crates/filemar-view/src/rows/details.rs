//! Rows of the details view: icon and name, then one cell per shown column.

use super::{Frame, RowFacts, RowsCx, RowsStyle};
use crate::marks;
use crate::paint::{self, IconCtx, ItemState};
use crate::view_cx::ViewMut;
use crate::view_host::ItemIcons;
use filemar_core::settings::Column;
use filemar_fs::listing::{FileType, ItemIx};
use filemar_ui_base::format;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use std::fmt::Write as _;
use std::ops::Range;

/// Smallest zoomed icon of the details and list views that shows thumbnails.
pub const THUMBNAIL_MIN: f32 = 32.0;

/// Paints the visible rows in the header's columns; returns them.
pub(super) fn paint(
    rcx: &mut RowsCx<'_, '_>,
    painter: &mut Painter,
    frame: &Frame,
    ic: &mut IconCtx,
    style: RowsStyle,
) -> Range<usize> {
    let RowsCx { vcx, facts, header, groups } = rcx;
    let (p, icon_size) = (ic.palette, style.icon);
    let stripe = paint::stripe(p);
    let rows = frame.layout.visible(frame.viewport, vcx.core.shown().view().len());
    for row in rows.clone() {
        let item = vcx.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        let st = ItemState::of(&*vcx.core, item, row);
        // Counted from the row's group, so every group starts with a plain row.
        let start = groups.map_or(0, |g| g.group_start(row));
        let striped = style.stripes && (row - start) % 2 == 1;
        if striped {
            painter.rect(rect, 0.0, stripe);
        }
        let under = paint::background(painter, rect.shrink2(v2(0.0, 1.0)), st, p);
        let under = if striped && under == p.content { stripe } else { under };
        marks::bar(painter, rect, vcx.compare_marks().and_then(|m| m.get(item).copied()), p);
        let it = *vcx.core.listing().item(item);
        let fade = vcx.fade(item, &it);
        for &(c, x, w) in &header.cols {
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
                    painter.clipped(clip, |pt| paint::icon(&vcx.read(), pt, ic, icon, item, icon_size, under));
                    let x0 = icon.right() + m::ICON_GAP;
                    let max = cell.right() - m::CELL_PAD - x0;
                    let tags = vcx.tag_set(item);
                    let dots = if tags.is_empty() { 0.0 } else { marks::dots_width(tags) + m::TAG_GAP };
                    let name = vcx.display_name(item);
                    let (line, short) = painter.name_line(name, faded(p.text, fade), (max - dots).max(0.0));
                    if short && st.hovered {
                        let size = v2(f32::from(line.width()), rect.height());
                        let tip = Rect::from_min_size(v2(x0, rect.top()), size);
                        let at = vcx.core.content().item_ref(item);
                        vcx.core.pointer_mut().tip = Some((tip, at));
                    }
                    painter.clipped(clip, |pt| pt.line(&line, x0, cy, Size::Body));
                    if !tags.is_empty() {
                        let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                        let colors = vcx.tag_colors();
                        painter.clipped(clip, |pt| marks::paint_dots(pt, left, cy, tags, colors, under));
                    }
                }
                Column::Tags => {
                    let tags = vcx.tag_set(item);
                    if !tags.is_empty() {
                        let left = cell.left() + m::CELL_PAD;
                        let colors = vcx.tag_colors();
                        let w = painter.clipped(clip, |pt| marks::paint_dots(pt, left, cy, tags, colors, under));
                        let mut text = vcx.core.viewport_mut().take_scratch();
                        facts.tag_names_into(tags, &mut text);
                        let color = faded(p.text_secondary, fade);
                        let pos = v2(left + w + m::TAG_GAP, cy);
                        painter.clipped(clip, |pt| pt.text(pos, Align::Left, &text, Size::Body, color));
                        vcx.core.viewport_mut().put_scratch(text);
                    }
                }
                Column::Status => {
                    if style.cloud {
                        painter.clipped(clip, |pt| paint::cloud_status(pt, cell.center(), &it, p));
                    }
                }
                _ => {
                    let mut text = vcx.core.viewport_mut().take_scratch();
                    let right = cell_text(vcx, *facts, &mut *ic.icons, c, item, &it, &mut text);
                    if text.is_empty() {
                        vcx.core.viewport_mut().put_scratch(text);
                        continue;
                    }
                    let color = faded(p.text_secondary, fade);
                    let (pos, align) = if right {
                        (v2(cell.right() - m::CELL_PAD, cy), Align::Right)
                    } else {
                        (v2(cell.left() + m::CELL_PAD, cy), Align::Left)
                    };
                    painter.clipped(clip, |pt| pt.text(pos, align, &text, Size::Body, color));
                    vcx.core.viewport_mut().put_scratch(text);
                }
            }
        }
    }
    rows
}

/// Formats the text of column `c` into `buf`; returns true for right-aligned columns.
fn cell_text(
    vcx: &ViewMut<'_>,
    facts: &dyn RowFacts,
    icons: &mut dyn ItemIcons,
    c: Column,
    item: ItemIx,
    it: &filemar_fs::listing::FileItem,
    buf: &mut String,
) -> bool {
    let core = &*vcx.core;
    match c {
        Column::Modified => format::date(it.modified, buf),
        Column::Created => format::date(it.created, buf),
        Column::Accessed => format::date(core.listing().accessed(item), buf),
        Column::Changed => format::date(core.listing().changed(item), buf),
        Column::Size => {
            if it.is_dir() && !vcx.folder_size_known(item) {
                buf.clear();
            } else {
                format::size_kb(it.size, buf);
            }
            return true;
        }
        Column::Type => {
            let ty = core.listing().file_type(item);
            buf.clear();
            match icons.type_name(&ty) {
                Some(name) => buf.push_str(name),
                None => type_fallback(&ty, buf),
            }
        }
        Column::Attributes => format::attributes(it, buf),
        Column::Folder => facts.result_folder(core, item, buf),
        Column::Match => {
            buf.clear();
            if let Some(found) = facts.result_match(item) {
                let _ = write!(buf, "{found}");
            }
        }
        Column::Dimensions => {
            buf.clear();
            if let Some(size) = facts.media(item).and_then(|m| m.dimensions) {
                use std::fmt::Write as _;
                let _ = write!(buf, "{} × {}", size.width, size.height);
            }
        }
        Column::Duration => {
            buf.clear();
            if let Some(duration) = facts.media(item).and_then(|m| m.duration) {
                filemar_fs::usage::format_duration(duration, buf);
            }
            return true;
        }
        Column::Compare => {
            let text = vcx.compare_marks().and_then(|m| m.get(item).copied()).map(marks::mark_text);
            buf.clear();
            buf.extend(text);
        }
        Column::Hash => facts.compared_hash(core, item, buf),
        Column::Checksum => facts.compared_checksum(item, buf),
        Column::Name | Column::Status | Column::Tags => buf.clear(),
    }
    false
}

/// Type text until (or if) the system names it: "Folder", "TXT File", "File".
pub fn type_fallback(ty: &FileType, out: &mut String) {
    match ty {
        FileType::Folder => out.push_str(filemar_i18n::t("list.folder")),
        FileType::File(None) => out.push_str(filemar_i18n::t("common.file")),
        FileType::File(Some(ext)) => {
            out.extend(ext.as_str().chars().flat_map(char::to_uppercase));
            out.push_str(filemar_i18n::t("list.file_suffix"));
        }
    }
}
