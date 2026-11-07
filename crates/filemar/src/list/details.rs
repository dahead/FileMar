//! Rows of the details view: icon and name, then one cell per shown column.

use super::paint::{self, ItemState};
use super::show::Frame;
use super::{Env, FileList, format};
use crate::theme::metrics as m;
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use filemar_core::settings::Column;

/// Smallest zoomed icon of the details and list views that shows thumbnails.
pub(super) const THUMBNAIL_MIN: f32 = 32.0;

pub(super) fn paint(list: &mut FileList, ui: &mut Ui, frame: &Frame, env: &mut Env) {
    let p = env.palette;
    let painter = ui.painter().with_clip_rect(frame.clip);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let cols = std::mem::take(&mut list.header.cols);
    let cloud = list.is_cloud();
    let icon_size = env.settings.icon_size(filemar_core::settings::ViewMode::Details) as f32;
    // Zoomed rows are tall enough for a recognizable thumbnail.
    let thumbnails = env.settings.show_thumbnails && icon_size >= THUMBNAIL_MIN;
    let mut tooltip = None;
    let mut git_tip = None;
    for row in frame.layout.visible(frame.viewport, list.view.len()) {
        let item = list.view[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        let st: ItemState = list.item_state(item, row);
        paint::background(&painter, rect.shrink2(vec2(0.0, 1.0)), st, p);
        super::compare::bar(&painter, rect, list.compare_mark(item), p);
        let it = *list.listing.item(item as usize);
        let fade = list.fade(item, &it);
        for &(c, x, w) in &cols {
            let cell = Rect::from_min_size(pos2(rect.left() + x, rect.top()), vec2(w, rect.height()));
            let clip = cell.shrink2(vec2(1.0, 0.0)).intersect(frame.clip);
            if !clip.is_positive() {
                continue;
            }
            let cell_painter = painter.with_clip_rect(clip);
            let text_left = pos2(cell.left() + m::CELL_PAD, cell.center().y);
            match c {
                Column::Name => {
                    let icon = Rect::from_center_size(
                        pos2(cell.left() + m::CELL_PAD + icon_size / 2.0, cell.center().y),
                        vec2(icon_size, icon_size),
                    );
                    paint::icon(list, env.icons, ui, icon, item, icon_size, thumbnails);
                    let x0 = icon.right() + m::ICON_GAP;
                    let max = cell.right() - m::CELL_PAD - x0;
                    let name = list.listing.name(item as usize);
                    let (galley, short) = paint::name_galley(ui, name, &font, p.text.gamma_multiply(fade), max);
                    let pos = pos2(x0, cell.center().y - galley.size().y / 2.0);
                    if short && st.hovered {
                        tooltip = Some((Rect::from_min_size(pos, galley.size()), item));
                    }
                    cell_painter.galley(pos, galley, p.text);
                }
                Column::Git => {
                    if let Some(state) = list.git_state(item) {
                        let color = super::git::color(state, p, ui.visuals().error_fg_color);
                        cell_painter.text(cell.center(), Align2::CENTER_CENTER, state.letter(), font.clone(), color);
                        if st.hovered && ui.rect_contains_pointer(cell) {
                            git_tip = Some((cell, state));
                        }
                    }
                }
                Column::Status => {
                    if cloud {
                        paint::cloud_status(&cell_painter, cell.center(), &it, p, &font);
                    }
                }
                _ => {
                    let align = cell_text(list, env, c, item, &it);
                    if list.buf.is_empty() {
                        continue;
                    }
                    let color = p.text_secondary.gamma_multiply(fade);
                    let (pos, anchor) = if align {
                        (pos2(cell.right() - m::CELL_PAD, cell.center().y), Align2::RIGHT_CENTER)
                    } else {
                        (text_left, Align2::LEFT_CENTER)
                    };
                    cell_painter.text(pos, anchor, &list.buf, font.clone(), color);
                }
            }
        }
    }
    list.header.cols = cols;
    if let Some((rect, state)) = git_tip {
        let tip = filemar_core::i18n::t(state.label());
        ui.interact(rect, ui.scope_id().with("git_tip"), Sense::hover()).on_hover_text(tip);
    }
    if let Some((rect, item)) = tooltip {
        let name = list.listing.name(item as usize).to_owned();
        ui.interact(rect, ui.scope_id().with("name_tip"), Sense::hover()).on_hover_text(name);
    }
}

/// Formats the text of column `c` into `list.buf`; returns true for right-aligned columns.
fn cell_text(list: &mut FileList, env: &mut Env, c: Column, item: u32, it: &filemar_core::listing::FileItem) -> bool {
    let buf = &mut list.buf;
    match c {
        Column::Modified => format::date(it.modified, buf),
        Column::Created => format::date(it.created, buf),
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
            match env.icons.type_name(ext, it.is_dir()) {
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
