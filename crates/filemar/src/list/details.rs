//! Rows of the details view: icon and name, then one cell per shown column.

use super::canvas::Frame;
use super::columns::Col;
use super::geom::{Rect, v2};
use super::paint::{self, IconCtx, ItemState};
use super::text::{Align, Painter, Size, faded};
use super::{FileList, format};
use crate::icons::Icons;
use crate::plugins::view::CellAlign;
use crate::theme::metrics as m;
use filemar_core::settings::Column;

/// Smallest zoomed icon of the details and list views that shows thumbnails.
pub(super) const THUMBNAIL_MIN: f32 = 32.0;

pub(super) fn paint(list: &mut FileList, painter: &mut Painter, frame: &Frame, ic: &mut IconCtx, icon_size: f32) {
    let p = ic.palette;
    let cols = std::mem::take(&mut list.header.cols);
    let cloud = list.is_cloud();
    let rows = frame.layout.visible(frame.viewport, list.view.len());
    for row in rows.clone() {
        let item = list.view[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        let st: ItemState = list.item_state(item, row);
        let under = paint::background(painter, rect.shrink2(v2(0.0, 1.0)), st, p);
        super::compare::bar(painter, rect, list.compare_mark(item), p);
        let it = *list.listing.item(item as usize);
        let fade = list.fade(item, &it);
        for &(c, x, w) in &cols {
            let cell = Rect::from_min_size(v2(rect.left() + x, rect.top()), v2(w, rect.height()));
            let clip = cell.shrink2(v2(1.0, 0.0)).intersect(frame.clip);
            if !clip.is_positive() {
                continue;
            }
            let cy = cell.center().y;
            let c = match c {
                Col::Std(c) => c,
                Col::Plugin(serial) => {
                    plugin_cell(list, painter, serial, item, (cell, clip), st.hovered, p);
                    continue;
                }
            };
            match c {
                Column::Name => {
                    let icon = Rect::from_center_size(
                        v2(cell.left() + m::CELL_PAD + icon_size / 2.0, cy),
                        v2(icon_size, icon_size),
                    );
                    painter.clipped(clip, |pt| paint::icon(list, pt, ic, icon, item, icon_size, under));
                    let x0 = icon.right() + m::ICON_GAP;
                    let max = cell.right() - m::CELL_PAD - x0;
                    let name = list.display_name(item as usize);
                    let color = list.plugin_name_color(item).unwrap_or(p.text);
                    let (line, short) = painter.name_line(name, faded(color, fade), max);
                    if short && st.hovered {
                        let size = v2(f32::from(line.width()), rect.height());
                        list.pointer.tip = Some((Rect::from_min_size(v2(x0, rect.top()), size), item));
                    }
                    painter.clipped(clip, |pt| pt.line(&line, x0, cy, Size::Body));
                }
                Column::Git => {
                    if let Some(state) = list.git_state(item) {
                        let color = super::git::color(state, p, paint::ERROR);
                        painter.clipped(clip, |pt| {
                            pt.text(cell.center(), Align::Center, state.letter(), Size::Body, color)
                        });
                        if st.hovered && cell.contains(list.pointer.pos) {
                            list.pointer.cell_tip = Some((cell, filemar_core::i18n::t(state.label()).into()));
                        }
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
    list.header.cols = cols;
    list.request_media(rows);
}

/// The cell of a plugin column: the text of the item's mark in the mark's color, its label as tooltip.
fn plugin_cell(
    list: &mut FileList,
    painter: &mut Painter,
    serial: u32,
    item: u32,
    (cell, clip): (Rect, Rect),
    hovered: bool,
    p: &crate::theme::Palette,
) {
    let (Some(marks), Some(column)) = (list.plugins.marks.as_ref(), list.header.plugin(serial)) else { return };
    let Some(mark) = marks.mark(&column.plugin, &column.id, list.listing.name(item as usize)) else { return };
    let color = mark.color(p.dark).unwrap_or(p.text_secondary);
    let cy = cell.center().y;
    let (pos, align) = match column.align {
        CellAlign::Left => (v2(cell.left() + m::CELL_PAD, cy), Align::Left),
        CellAlign::Center => (cell.center(), Align::Center),
        CellAlign::Right => (v2(cell.right() - m::CELL_PAD, cy), Align::Right),
    };
    painter.clipped(clip, |pt| pt.text(pos, align, &mark.text, Size::Body, color));
    if hovered && !mark.label.is_empty() && cell.contains(list.pointer.pos) {
        list.pointer.cell_tip = Some((cell, mark.label.clone()));
    }
}

/// Formats the text of column `c` into `list.buf`; returns true for right-aligned columns.
fn cell_text(
    list: &mut FileList,
    icons: &mut Icons,
    c: Column,
    item: u32,
    it: &filemar_core::listing::FileItem,
) -> bool {
    let buf = &mut list.buf;
    match c {
        Column::Modified => format::date(it.modified, buf),
        Column::Created => format::date(it.created, buf),
        Column::Accessed => format::date(list.listing.accessed(item as usize), buf),
        Column::Changed => format::date(list.listing.changed(item as usize), buf),
        Column::Size => {
            if it.is_dir() && !list.folder_size_known(item) {
                list.buf.clear();
            } else {
                format::size_kb(it.size, &mut list.buf);
            }
            return true;
        }
        Column::Type => {
            let ext = list.listing.ext(item as usize);
            buf.clear();
            match icons.type_name(ext, it.is_dir()) {
                Some(name) => buf.push_str(name),
                None => type_fallback(ext, it.is_dir(), buf),
            }
        }
        Column::Attributes => format::attributes(it, buf),
        Column::Folder => {
            let mut text = std::mem::take(&mut list.buf);
            list.result_folder(item as usize, &mut text);
            list.buf = text;
        }
        Column::Match => {
            let mut text = std::mem::take(&mut list.buf);
            text.clear();
            text.push_str(list.result_match(item as usize));
            list.buf = text;
        }
        Column::Dimensions => {
            let dimensions = list.media_info(item).and_then(|m| m.dimensions);
            list.buf.clear();
            if let Some((w, h)) = dimensions {
                use std::fmt::Write as _;
                let _ = write!(list.buf, "{w} × {h}");
            }
        }
        Column::Duration => {
            let duration = list.media_info(item).and_then(|m| m.duration);
            list.buf.clear();
            if let Some(seconds) = duration {
                filemar_core::media::format_duration(seconds, &mut list.buf);
            }
            return true;
        }
        Column::Name | Column::Status | Column::Git => buf.clear(),
    }
    false
}

/// Type text until (or if) the system names it: "Folder", "TXT File", "File".
pub fn type_fallback(ext: &str, dir: bool, out: &mut String) {
    if dir {
        out.push_str(filemar_core::i18n::t("Folder"));
    } else if ext.is_empty() {
        out.push_str(filemar_core::i18n::t("File"));
    } else {
        out.extend(ext.chars().flat_map(char::to_uppercase));
        out.push_str(filemar_core::i18n::t(" File"));
    }
}
