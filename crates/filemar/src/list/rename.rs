//! Inline rename (F2): a text field over the name with the name without extension selected. Enter or clicking
//! elsewhere renames, Esc cancels. Invalid names are reported next to the field while typing; the rename itself
//! runs on a worker thread.

use super::selection::row_of;
use super::show::Frame;
use super::{Async, Env, FileList};
use crate::theme::metrics as m;
use egui::text::{CCursor, CCursorRange};
use egui::{Key, Rect, TextEdit, Ui, pos2, vec2};
use filemar_core::naming::split_name;
use filemar_core::settings::{Column, ViewMode};

pub(super) struct Rename {
    item: u32,
    text: String,
    original: String,
    /// Characters selected when the field opens (the name without extension).
    stem_chars: usize,
    started: bool,
}

impl FileList {
    /// Starts renaming the focused (or first selected) item.
    pub fn begin_rename(&mut self) {
        if self.is_read_only() {
            return;
        }
        let item =
            self.sel.cursor.filter(|&c| self.sel.is_selected(c)).or_else(|| self.sel.in_order(&self.view).next());
        let Some(item) = item else { return };
        let name = self.listing.name(item as usize);
        let (stem, _) = split_name(name, self.listing.item(item as usize).is_dir());
        self.rename = Some(Rename {
            item,
            text: name.to_owned(),
            original: name.to_owned(),
            stem_chars: stem.chars().count(),
            started: false,
        });
        self.scroll_to = Some(item);
    }

    fn commit_rename(&mut self, r: Rename) {
        let rules = self.platform.name_rules();
        let new = rules.clean(&r.text).to_owned();
        if new == r.original || rules.problem(&new).is_some() {
            return;
        }
        let folder = self.item_folder(r.item as usize);
        let from = self.item_path(r.item as usize);
        let to = folder.join(&new);
        let case_only = self.platform.path_case().eq(&new, &r.original);
        let tx = self.async_tx.clone();
        let ctx = self.ctx.clone();
        let _ = std::thread::Builder::new().name("rename".into()).spawn(move || {
            let result = if !case_only && to.symlink_metadata().is_ok() {
                Err(filemar_core::tf!("Cannot rename: “{}” already exists in this folder.", new))
            } else {
                std::fs::rename(&from, &to).map_err(|e| filemar_core::tf!("Cannot rename “{}”: {}", r.original, e))
            };
            let _ = tx.send(match result {
                Ok(()) => Async::Renamed { folder, old: r.original, new },
                Err(e) => Async::Error(e),
            });
            ctx.request_repaint();
        });
    }
}

pub(super) fn show(list: &mut FileList, ui: &mut Ui, frame: &Frame, env: &mut Env) {
    let Some(r) = list.rename.as_ref() else { return };
    let Some(row) = row_of(&list.view, r.item) else {
        list.rename = None;
        return;
    };
    let rect = field_rect(list, frame, row, env);
    let Some(r) = list.rename.as_mut() else { return };
    let id = ui.scope_id().with("rename_field");
    let font = egui::TextStyle::Body.resolve(ui.style());
    let edit = TextEdit::singleline(&mut r.text).id(id).font(font).margin(vec2(4.0, 2.0)).desired_width(rect.width());
    let resp = ui.put(rect, edit);
    if !r.started {
        r.started = true;
        resp.request_focus();
        if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
            let range = CCursorRange::two(CCursor::new(0), CCursor::new(r.stem_chars));
            state.cursor.set_char_range(Some(range));
            state.store(ui.ctx(), id);
        }
    }
    let rules = list.platform.name_rules();
    let problem = rules.problem(rules.clean(&r.text)).map(|p| p.message());
    if let Some(problem) = problem {
        let pos = pos2(rect.left(), rect.bottom() + 2.0);
        let small = egui::TextStyle::Small.resolve(ui.style());
        let painter = ui.painter();
        let galley = painter.layout_no_wrap(problem.to_owned(), small, ui.visuals().error_fg_color);
        let bg = Rect::from_min_size(pos, galley.size() + vec2(12.0, 6.0));
        painter.rect_filled(bg, m::RADIUS_CONTROL, env.palette.popup);
        painter.galley(bg.min + vec2(6.0, 3.0), galley, env.palette.text);
    }
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if escape {
        list.rename = None;
        return;
    }
    if resp.lost_focus() {
        if enter && problem.is_some() {
            resp.request_focus(); // Enter with an invalid name: keep editing, the reason is shown.
            return;
        }
        if let Some(r) = list.rename.take() {
            list.commit_rename(r);
        }
    }
}

/// Where the text field goes: over the name of the item in `row`.
fn field_rect(list: &FileList, frame: &Frame, row: usize, env: &Env) -> Rect {
    let item = frame.screen_rect(frame.layout.item_rect(row));
    let text_left = m::CELL_PAD + m::ICON_SMALL + m::ICON_GAP - 4.0;
    let h = m::LIST_ROW_HEIGHT - 4.0;
    match list.mode {
        ViewMode::Details => {
            let (x, w) = list.header.cols.iter().find(|c| c.0 == Column::Name).map_or((0.0, 200.0), |c| (c.1, c.2));
            let left = item.left() + x + text_left;
            Rect::from_min_max(
                pos2(left, item.center().y - h / 2.0),
                pos2(item.left() + x + w - 4.0, item.center().y + h / 2.0),
            )
        }
        ViewMode::List => Rect::from_min_max(
            pos2(item.left() + text_left, item.center().y - h / 2.0),
            pos2(item.right() - 2.0, item.center().y + h / 2.0),
        ),
        ViewMode::Tiles => {
            let left = item.left() + m::CELL_PAD + m::TILE_ICON + m::ICON_GAP - 2.0;
            Rect::from_min_max(pos2(left, item.top() + 4.0), pos2(item.right() - 4.0, item.top() + 4.0 + h))
        }
        ViewMode::MediumIcons | ViewMode::LargeIcons => {
            let icon =
                if list.mode == ViewMode::MediumIcons { m::MEDIUM_ICON } else { env.settings.large_icon_size as f32 };
            let top = item.top() + 6.0 + icon + 2.0;
            Rect::from_min_max(pos2(item.left() + 2.0, top), pos2(item.right() - 2.0, top + h))
        }
    }
}
