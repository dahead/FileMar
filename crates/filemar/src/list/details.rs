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
    for row in rows {
        let item = list.view[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        let st: ItemState = list.item_state(item, row);
        let under = paint::background(painter, rect.shrink2(v2(0.0, 1.0)), st, p);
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
}

/// The text of node `item` in the column `serial` of one of its plugin's fields, formatted by the field's kind, and
/// the column's alignment; `None` where no nodes are shown or the column is none of their fields.
fn node_cell(list: &FileList, serial: u32, item: u32, out: &mut String) -> Option<CellAlign> {
    let column = list.header.plugin(serial)?;
    let value = list.node_value(&column.plugin, &column.id, item as usize)?;
    value_text(value, column.kind, out);
    Some(column.align)
}

/// Formats a node's value by the kind of its field (`FIELD_TEXT` … `FIELD_PATH`): a size like a file's, a time
/// like a file's date, a number with the digit grouping of the UI language; nothing for no value.
pub(super) fn value_text(value: filemar_plugin_host::client::Value<'_>, kind: u32, out: &mut String) {
    use filemar_plugin_api::abi::{FIELD_SIZE, FIELD_TIME};
    use filemar_plugin_host::client::Value;
    out.clear();
    match (value, kind) {
        (Value::None, _) => {}
        (Value::Text(text), _) => out.push_str(text),
        (Value::Number(bytes), FIELD_SIZE) => format::size_kb(u64::try_from(bytes).unwrap_or(0), out),
        (Value::Number(seconds), FIELD_TIME) => format::date(seconds, out),
        (Value::Number(number), _) => {
            if number < 0 {
                out.push('-');
            }
            format::thousands(number.unsigned_abs(), out);
        }
    }
}

thread_local! {
    /// The text of the number cell being painted.
    static NUMBER_CELL: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The cell of a plugin column: the item's cell text (API 0.5), else the texts of its marks in their colors (", "
/// between them), their labels as tooltip.
fn plugin_cell(
    list: &mut FileList,
    painter: &mut Painter,
    serial: u32,
    item: u32,
    (cell, clip): (Rect, Rect),
    hovered: bool,
    p: &crate::theme::Palette,
) {
    let cy = cell.center().y;
    let at = |align: CellAlign| match align {
        CellAlign::Left => (v2(cell.left() + m::CELL_PAD, cy), Align::Left),
        CellAlign::Center => (cell.center(), Align::Center),
        CellAlign::Right => (v2(cell.right() - m::CELL_PAD, cy), Align::Right),
    };
    // A node carries its values itself: the column's field says how they are shown.
    let mut text = std::mem::take(&mut list.buf);
    let shown = node_cell(list, serial, item, &mut text);
    if let Some(align) = shown {
        let (pos, align) = at(align);
        painter.clipped(clip, |pt| pt.text(pos, align, &text, Size::Body, p.text_secondary));
    }
    list.buf = text;
    if shown.is_some() {
        return;
    }
    let Some(column) = list.header.plugin(serial) else { return };
    let Some(marks) = list.plugins.marks.as_ref() else { return };
    let in_plugin = list.in_plugin_folder();
    let key = super::plugin_order::key_of(&list.listing, &list.level, in_plugin, item);
    if let Some(text) = marks.cell(&column.plugin, &column.id, &key) {
        let (pos, align) = at(column.align);
        // The value of a field that is a number, a size or a time comes in digits and is shown by its kind.
        let number = (column.kind != filemar_plugin_api::abi::FIELD_TEXT).then(|| text.parse::<i64>().ok()).flatten();
        match number {
            // Formatted into a buffer kept between cells: no allocation per cell.
            Some(number) => NUMBER_CELL.with_borrow_mut(|shown| {
                value_text(filemar_plugin_host::client::Value::Number(number), column.kind, shown);
                painter.clipped(clip, |pt| pt.text(pos, align, shown, Size::Body, p.text_secondary));
            }),
            None => {
                painter.clipped(clip, |pt| pt.text(pos, align, text, Size::Body, p.text_secondary));
            }
        }
        return;
    }
    let mut shown = marks.marks(&column.plugin, &column.id, &key).peekable();
    let Some(first) = shown.next() else { return };
    let color = |m: &crate::plugins::view::PluginMark| m.color(p.dark).unwrap_or(p.text_secondary);
    let several = shown.peek().is_some();
    if several {
        // Several marks: one after the other from the left, each in its color.
        let mut x = cell.left() + m::CELL_PAD;
        painter.clipped(clip, |pt| {
            x += pt.text(v2(x, cy), Align::Left, &first.text, Size::Body, color(first));
            for mark in shown {
                x += pt.text(v2(x, cy), Align::Left, ", ", Size::Body, p.text_secondary);
                x += pt.text(v2(x, cy), Align::Left, &mark.text, Size::Body, color(mark));
            }
        });
    } else {
        let (pos, align) = at(column.align);
        painter.clipped(clip, |pt| pt.text(pos, align, &first.text, Size::Body, color(first)));
    }
    if !hovered || !cell.contains(list.pointer.pos) {
        return;
    }
    // The tooltip: the marks' labels (built only for the cell under the pointer).
    let tip: gpui::SharedString = if several {
        let labels: Vec<&str> =
            marks.marks(&column.plugin, &column.id, &key).map(|m| m.label.as_ref()).filter(|l| !l.is_empty()).collect();
        labels.join(", ").into()
    } else {
        first.label.clone()
    };
    if !tip.is_empty() {
        list.pointer.cell_tip = Some((cell, tip));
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
    // A value an entry of a virtual file system does not have is an empty cell, never "0 KB".
    let key = match c {
        Column::Size => Some(filemar_core::listing::sort::SortKey::Size),
        Column::Modified => Some(filemar_core::listing::sort::SortKey::Modified),
        Column::Created => Some(filemar_core::listing::sort::SortKey::Created),
        _ => None,
    };
    if key.is_some_and(|k| it.lacks(k)) {
        list.buf.clear();
        return c == Column::Size;
    }
    // The type of a node is what its plugin calls it.
    if c == Column::Type && list.in_vfs_level() {
        let mut text = std::mem::take(&mut list.buf);
        text.clear();
        text.push_str(list.node_type_label(item as usize).unwrap_or_default());
        list.buf = text;
        return false;
    }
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
        Column::Name | Column::Status => buf.clear(),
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
