//! Virtualized details table: only visible rows are built; selection and keyboard navigation.

use crate::app::SpikeApp;
use egui::{Align, Key, Sense};
use egui_extras::{Column, TableBuilder};
use filemar_spike::format;
use filemar_spike::order::SortKey;

const ROW_HEIGHT: f32 = 20.0;

pub fn show(app: &mut SpikeApp, ui: &mut egui::Ui) {
    handle_keys(app, ui);
    let mut builder = TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .column(Column::remainder().at_least(200.0).clip(true))
        .column(Column::initial(90.0).resizable(true))
        .column(Column::initial(140.0).resizable(true))
        .column(Column::initial(80.0).resizable(true));
    if let Some(row) = app.scroll_to.take() {
        builder = builder.scroll_to_row(row, Some(Align::Center));
    }
    let mut clicked_sort = None;
    let mut clicked_row = None;
    let mut size_buf = String::new();
    let mut date_buf = String::new();
    builder
        .header(ROW_HEIGHT + 4.0, |mut header| {
            for (key, label) in [
                (SortKey::Name, "Name"),
                (SortKey::Size, "Size"),
                (SortKey::Modified, "Modified"),
                (SortKey::Type, "Type"),
            ] {
                header.col(|ui| {
                    let arrow = match (app.sort_key == key, app.descending) {
                        (true, false) => " ⏶",
                        (true, true) => " ⏷",
                        _ => "",
                    };
                    if ui.button(format!("{label}{arrow}")).clicked() {
                        clicked_sort = Some(key);
                    }
                });
            }
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, app.view.len(), |mut row| {
                let row_index = row.index();
                let i = app.view[row_index] as usize;
                let entry = app.listing.entries[i];
                row.set_selected(app.selected[i]);
                row.col(|ui| {
                    let name = app.listing.name(i);
                    if entry.is_dir() {
                        ui.label(format!("📁 {name}"));
                    } else {
                        ui.label(name);
                    }
                });
                row.col(|ui| {
                    if !entry.is_dir() {
                        format::size(entry.size, &mut size_buf);
                        ui.label(size_buf.as_str());
                    }
                });
                row.col(|ui| {
                    format::date(entry.mtime, &mut date_buf);
                    ui.label(date_buf.as_str());
                });
                row.col(|ui| {
                    ui.label(if entry.is_dir() { "Folder" } else { app.listing.ext(i) });
                });
                if row.response().clicked() {
                    clicked_row = Some(row_index);
                }
            });
        });
    if let Some(key) = clicked_sort {
        app.set_sort(key);
    }
    if let Some(r) = clicked_row {
        let mods = ui.input(|i| i.modifiers);
        click(app, r, mods.command, mods.shift);
    }
}

fn click(app: &mut SpikeApp, row: usize, ctrl: bool, shift: bool) {
    let i = app.view[row] as usize;
    if shift && let Some(anchor) = app.cursor {
        if !ctrl {
            app.selected.fill(false);
        }
        let (a, b) = if anchor <= row { (anchor, row) } else { (row, anchor) };
        for r in a..=b {
            app.selected[app.view[r] as usize] = true;
        }
        return;
    }
    if ctrl {
        app.selected[i] = !app.selected[i];
    } else {
        app.selected.fill(false);
        app.selected[i] = true;
    }
    app.cursor = Some(row);
}

fn handle_keys(app: &mut SpikeApp, ui: &egui::Ui) {
    if app.view.is_empty() || ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let page = (ui.available_height() / ROW_HEIGHT) as usize;
    let last = app.view.len() - 1;
    let (down, up, pg_down, pg_up, home, end, shift) = ui.input(|i| {
        (
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::PageDown),
            i.key_pressed(Key::PageUp),
            i.key_pressed(Key::Home),
            i.key_pressed(Key::End),
            i.modifiers.shift,
        )
    });
    let current = app.cursor.unwrap_or(0);
    let target = if down {
        (current + 1).min(last)
    } else if up {
        current.saturating_sub(1)
    } else if pg_down {
        (current + page).min(last)
    } else if pg_up {
        current.saturating_sub(page)
    } else if home {
        0
    } else if end {
        last
    } else {
        return;
    };
    if shift {
        click(app, target, false, true);
    } else {
        click(app, target, false, false);
    }
    app.cursor = Some(target);
    app.scroll_to = Some(target);
}
