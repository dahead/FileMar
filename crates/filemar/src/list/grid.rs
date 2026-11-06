//! Items of the list, tiles and icon views (one cell per item, see [`super::layout::Layout`]).

use super::paint::{self, ItemState};
use super::show::Frame;
use super::{Env, FileList, details, format};
use crate::theme::metrics as m;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align, Rect, Sense, Ui, pos2, vec2};
use filemar_core::settings::ViewMode;

pub(super) fn paint(list: &mut FileList, ui: &mut Ui, frame: &Frame, env: &mut Env) {
    let p = env.palette;
    let painter = ui.painter().with_clip_rect(frame.clip);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mode = list.mode;
    let thumbnails = env.settings.show_thumbnails && mode != ViewMode::List;
    let icon_size = match mode {
        ViewMode::List | ViewMode::Details => m::ICON_SMALL,
        ViewMode::Tiles => m::TILE_ICON,
        ViewMode::MediumIcons => m::MEDIUM_ICON,
        ViewMode::LargeIcons => env.settings.large_icon_size as f32,
    };
    let mut tooltip = None;
    for row in frame.layout.visible(frame.viewport, list.view.len()) {
        let item = list.view[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        if !rect.intersects(frame.clip) {
            continue;
        }
        let st: ItemState = list.item_state(item, row);
        paint::background(&painter, rect, st, p);
        super::compare::bar(&painter, rect, list.compare_mark(item), p);
        let it = *list.listing.item(item as usize);
        let fade = list.fade(item, &it);
        let text = p.text.gamma_multiply(fade);
        let name = list.listing.name(item as usize);
        match mode {
            ViewMode::List | ViewMode::Details => {
                let icon = Rect::from_center_size(
                    pos2(rect.left() + m::CELL_PAD + icon_size / 2.0, rect.center().y),
                    vec2(icon_size, icon_size),
                );
                paint::icon(list, env.icons, ui, icon, item, icon_size, false);
                let x0 = icon.right() + m::ICON_GAP;
                let (galley, short) = paint::name_galley(ui, name, &font, text, rect.right() - m::CELL_PAD - x0);
                let pos = pos2(x0, rect.center().y - galley.size().y / 2.0);
                if short && st.hovered {
                    tooltip = Some((Rect::from_min_size(pos, galley.size()), item));
                }
                painter.galley(pos, galley, text);
            }
            ViewMode::Tiles => {
                let icon = Rect::from_center_size(
                    pos2(rect.left() + m::CELL_PAD + icon_size / 2.0, rect.center().y),
                    vec2(icon_size, icon_size),
                );
                paint::icon(list, env.icons, ui, icon, item, icon_size, thumbnails);
                let x0 = icon.right() + m::ICON_GAP + 2.0;
                let max = rect.right() - m::CELL_PAD - x0;
                let (galley, short) = paint::name_galley(ui, name, &font, text, max);
                if short && st.hovered {
                    tooltip = Some((rect, item));
                }
                let line = galley.size().y;
                let mut y = rect.center().y - line * 1.5 + 2.0;
                painter.galley(pos2(x0, y), galley, text);
                y += line;
                list.buf.clear();
                let ext = list.listing.ext(item as usize);
                match env.icons.type_name(ext, it.is_dir()) {
                    Some(t) => list.buf.push_str(t),
                    None => details::type_fallback(ext, it.is_dir(), &mut list.buf),
                }
                let secondary = p.text_secondary.gamma_multiply(fade);
                let clip = painter.with_clip_rect(rect.intersect(frame.clip));
                clip.text(pos2(x0, y + 2.0), egui::Align2::LEFT_TOP, &list.buf, small.clone(), secondary);
                if !it.is_dir() {
                    format::size_human(it.size, &mut list.buf);
                    let pos = pos2(x0, y + 2.0 + small.size + 4.0);
                    clip.text(pos, egui::Align2::LEFT_TOP, &list.buf, small.clone(), secondary);
                }
            }
            ViewMode::MediumIcons | ViewMode::LargeIcons => {
                let icon = Rect::from_min_size(
                    pos2(rect.center().x - icon_size / 2.0, rect.top() + 6.0),
                    vec2(icon_size, icon_size),
                );
                paint::icon(list, env.icons, ui, icon, item, icon_size, thumbnails);
                let mut job = LayoutJob::single_section(name.to_owned(), TextFormat::simple(font.clone(), text));
                job.wrap = TextWrapping {
                    max_width: rect.width() - 8.0,
                    max_rows: 2,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                job.halign = Align::Center;
                let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                if galley.elided && st.hovered {
                    tooltip = Some((rect, item));
                }
                painter.galley(pos2(rect.center().x, icon.bottom() + 4.0), galley, text);
            }
        }
    }
    if let Some((rect, item)) = tooltip {
        let name = list.listing.name(item as usize).to_owned();
        ui.interact(rect, ui.scope_id().with("name_tip"), Sense::hover()).on_hover_text(name);
    }
}
