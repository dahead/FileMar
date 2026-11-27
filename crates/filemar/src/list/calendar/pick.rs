//! What a row of the day list stands for and what is selected. A file directly in the shown folder is one of the
//! list's own items, selected as in every view, so every command works on it. A file in a subfolder is picked like
//! the space views' deeper items: Open, Open file location, Copy path, Copy name and dragging work on it. A pick
//! replaces the list's selection and the other way round. Also the tooltips, where the context menu opens from the
//! keyboard, the rename field over a row, and opening a row or its folder.

use super::super::geom::{Rect, v2};
use super::super::{FileList, ListEvent};
use super::{NONE, Spot};
use crate::theme::{calendar as ts, metrics as m};
use filemar_core::calendar::days;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// Finds the list item of every listed file in the shown folder again after new files or a change of the list.
    pub(super) fn calendar_sync_items(&mut self) {
        let cal = &*self.views.calendar;
        let key = (cal.files_version, self.core.load_generation, self.core.content_version, self.core.view_version);
        if cal.items_key == Some(key) {
            return;
        }
        let table = self.calendar_list_table().cloned();
        let cal = &mut *self.views.calendar;
        cal.items_key = Some(key);
        cal.items.clear();
        cal.items.resize(cal.files.len(), NONE);
        let Some(table) = table else { return };
        if cal.flat.0 == cal.tables && !cal.flat.1.is_empty() {
            let len = self.core.listing.len();
            for (item, &f) in cal.items.iter_mut().zip(&cal.files) {
                *item = cal.flat.1.get(f as usize).copied().filter(|&i| (i as usize) < len).unwrap_or(NONE);
            }
            return;
        }
        for (k, &f) in cal.files.iter().enumerate() {
            if table.files[f as usize].folder != 0 {
                continue;
            }
            let item = self.core.names.lookup(&self.core.listing, table.os_name(f));
            // A hidden item the list does not show is picked instead.
            if let Some(i) = item.filter(|&i| self.core.show_hidden || !self.core.listing.item(i).is_hidden()) {
                cal.items[k] = i as u32;
            }
        }
    }

    /// The list item row `k` stands for.
    pub(super) fn calendar_row_item(&self, k: usize) -> Option<u32> {
        self.views.calendar.items.get(k).copied().filter(|&i| i != NONE)
    }

    /// Whether row `k` is selected (its list item, or its picked file).
    pub(super) fn calendar_row_selected(&self, k: usize) -> bool {
        match self.calendar_row_item(k) {
            Some(item) => self.core.sel.is_selected(item),
            None => {
                let file = self.views.calendar.files.get(k).copied();
                !self.has_selection() && file.is_some_and(|f| self.views.calendar.picked.contains(&f))
            }
        }
    }

    /// Selects row `k`: alone, or (`toggle`, Ctrl) added or removed, or (`range`, Shift) the rows from the last
    /// clicked one to it.
    pub(super) fn calendar_select_row(&mut self, k: usize, toggle: bool, range: bool) {
        let anchor = self.views.calendar.row_anchor.filter(|_| range).unwrap_or(k);
        if !range {
            self.views.calendar.row_anchor = Some(k);
        }
        if !toggle {
            self.calendar_clear_selection();
        }
        for r in anchor.min(k)..=anchor.max(k) {
            let on = !(toggle && self.calendar_row_selected(r));
            self.calendar_set_row(r, on);
        }
    }

    /// Selects or deselects row `r`; selecting a list item lets the picks go and the other way round.
    fn calendar_set_row(&mut self, r: usize, on: bool) {
        match self.calendar_row_item(r) {
            Some(item) => {
                self.views.calendar.picked.clear();
                self.core.sel.set(item, on);
                if on {
                    self.core.sel.cursor = Some(item);
                }
            }
            None => {
                let Some(&file) = self.views.calendar.files.get(r) else { return };
                self.core.sel.clear();
                let picked = &mut self.views.calendar.picked;
                picked.retain(|&f| f != file);
                if on {
                    picked.push(file);
                }
            }
        }
    }

    /// Lets the list's selection and the picked files go.
    pub(super) fn calendar_clear_selection(&mut self) {
        self.core.sel.clear();
        self.views.calendar.picked.clear();
    }

    /// Whether files are picked (the caller checks that the list has no selection).
    pub(in crate::list) fn calendar_has_picks(&self) -> bool {
        !self.views.calendar.picked.is_empty()
    }

    /// The picked files: path and whether it is a folder (never).
    pub(in crate::list) fn calendar_picked_paths(&self) -> Vec<(PathBuf, bool)> {
        let Some(table) = self.calendar_list_table() else { return Vec::new() };
        self.views.calendar.picked.iter().map(|&f| (table.path(f), false)).collect()
    }

    /// Esc: the picked files go; returns whether there were some.
    pub(super) fn calendar_drop_picks(&mut self) -> bool {
        let had = !self.views.calendar.picked.is_empty();
        self.views.calendar.picked.clear();
        had
    }

    /// The folder of row `k`'s file.
    fn calendar_row_folder(&self, k: usize) -> Option<PathBuf> {
        let table = self.calendar_list_table()?;
        let &f = self.views.calendar.files.get(k)?;
        Some(table.folder_path(table.files[f as usize].folder))
    }

    /// A double click on row `k`'s name: the file opens (one of the list's items as the list opens it, a deeper one
    /// as a picked file).
    pub(super) fn calendar_open_row(&mut self, k: usize, cx: &mut Context<Self>) {
        self.calendar_select_row(k, false, false);
        self.open_selected(cx);
    }

    /// A double click on row `k`'s folder line: the tab browses there; a middle click opens it in a new tab.
    pub(super) fn calendar_open_folder(&mut self, k: usize, new_tab: bool, cx: &mut Context<Self>) {
        let Some(folder) = self.calendar_row_folder(k) else { return };
        if new_tab {
            cx.emit(ListEvent::OpenInNewTab(folder));
        } else {
            self.navigate(folder, cx);
        }
    }

    /// Where the context menu opens from the keyboard: below the first selected row in view, else below the
    /// keyboard's day.
    pub(in crate::list) fn calendar_context_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let cal = &*self.views.calendar;
        let row = (0..cal.files.len()).find(|&k| self.calendar_row_selected(k)).map(|k| self.calendar_row_rect(k));
        let rect =
            row.filter(|r| cal.list_area.contains(r.center())).or_else(|| self.calendar_day_rect(cal.cursor?))?;
        let at = v2(rect.left() + ts::TEXT_PAD, rect.bottom());
        cal.area.contains(at).then(|| at.to_point())
    }

    /// Where the rename field of list item `item` goes: over its row's name, at least [`ts::RENAME_MIN`] wide.
    pub(in crate::list) fn calendar_rename_rect(&self, item: u32) -> Option<Rect> {
        let k = (0..self.views.calendar.files.len()).find(|&k| self.calendar_row_item(k) == Some(item))?;
        let row = self.calendar_row_rect(k);
        let list = self.views.calendar.list_area;
        if !list.contains(row.center()) {
            return None;
        }
        let (h, left) = (m::LIST_ROW_HEIGHT - 4.0, row.left() + 2.0 * ts::TEXT_PAD + ts::SWATCH - 4.0);
        let w = (row.right() - left).max(ts::RENAME_MIN).min(list.right() - left);
        let top = row.top() + ts::LIST_ROW * 0.32 - h / 2.0;
        Some(Rect::from_min_size(v2(left, top), v2(w, h)))
    }

    /// The rectangle a tooltip of `spot` goes over: a day's square, a row.
    pub(super) fn calendar_spot_rect(&self, spot: Spot) -> Option<Rect> {
        match spot {
            Spot::Day(d) => self.calendar_day_rect(d),
            Spot::Row(k) | Spot::Folder(k) => Some(self.calendar_row_rect(k).intersect(self.views.calendar.list_area)),
            Spot::Week(..) | Spot::Month(_) => None,
        }
    }

    /// The tooltip of the hovered square or row: a day's date, its files and their size; a row's path.
    pub(in crate::list) fn calendar_tip_text(&self) -> String {
        use super::super::format::{size_human, thousands};
        let cal = &*self.views.calendar;
        let Some((_, spot)) = cal.tip else { return String::new() };
        match spot {
            Spot::Day(day) => {
                let Some(table) = cal.table.as_deref() else { return String::new() };
                let count = table.counts(cal.kind).get(day);
                let (mut text, mut buf) = (String::new(), String::new());
                filemar_core::datetime::current().write_date(days::start(day), &mut text);
                thousands(u64::from(count.files), &mut buf);
                text.push_str("  ·  ");
                text.push_str(&filemar_core::tn!("space.files", count.files as usize, buf));
                if count.files > 0 {
                    size_human(count.bytes, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&buf);
                }
                text
            }
            Spot::Row(k) | Spot::Folder(k) => {
                if let Some(item) = self.calendar_row_item(k) {
                    return self.item_path(item as usize).to_string_lossy().into_owned();
                }
                let table = self.calendar_list_table();
                let path = table.zip(cal.files.get(k)).map(|(t, &f)| t.path(f));
                path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
            }
            Spot::Week(..) | Spot::Month(_) => String::new(),
        }
    }
}
