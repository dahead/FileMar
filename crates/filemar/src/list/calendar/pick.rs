//! What a row of the day list stands for and what is selected. A file directly in the shown folder is one of the
//! list's own items, selected as in every view, so every command works on it. A file in a subfolder is picked like
//! the space views' deeper items: Open, Open file location, Copy path, Copy name and dragging work on it. A pick
//! replaces the list's selection and the other way round. Also the tooltips, where the context menu opens from the
//! keyboard, the rename field over a row, and opening a row or its folder.

use super::super::geom::{Rect, v2};
use super::super::{FileList, ListEvent};
use super::Calendar;
use super::Spot;
use crate::list::view_cx::{ListRequest, ViewMut, ViewRead};
use crate::theme::{calendar as ts, metrics as m};
use filemar_fs::listing::ItemIx;
use filemar_scenes::calendar;
use gpui::Context;
use std::path::PathBuf;

impl Calendar {
    /// Finds the list item of every listed file in the shown folder again after new files or a change of the list.
    pub(super) fn sync_items(&mut self, vcx: &mut ViewMut<'_>) {
        let table = self.list_table().cloned();
        let Some(items) = self.items.rebuild((self.files_version, vcx.core.view_stamp())) else { return };
        items.clear();
        items.resize(self.files.len(), None);
        let Some(table) = table else { return };
        if self.flat.key().is_some_and(|k| k.0 == self.tables) {
            // Taken from the list's items: an older list's items stand for nothing now, removed search hits neither.
            let stamp = vcx.core.content().index_stamp();
            let Some(flat) = self.flat.get((self.tables, stamp)) else { return };
            for (item, &f) in items.iter_mut().zip(&self.files) {
                *item = flat.get(f as usize).and_then(|&i| vcx.core.content().resolve(stamp.at(i)));
            }
            return;
        }
        for (k, &f) in self.files.iter().enumerate() {
            if table.files()[f as usize].folder() != 0 {
                continue;
            }
            let item = vcx.core.content_mut().lookup(table.os_name(f));
            // A hidden item the list does not show is picked instead.
            if let Some(i) = item.filter(|&i| vcx.core.shown().show_hidden() || !vcx.core.listing().item(i).is_hidden())
            {
                items[k] = Some(i);
            }
        }
    }

    /// The list item of every row (`None`: a file below a subfolder), while they were found for the list as it is
    /// now; `None` between a change of the list and the next paint.
    fn row_items(&self, vcx: &ViewRead<'_>) -> Option<&[Option<ItemIx>]> {
        self.items.get((self.files_version, vcx.core.view_stamp())).map(Vec::as_slice)
    }

    /// The list item row `k` stands for.
    pub(super) fn row_item(&self, vcx: &ViewRead<'_>, k: usize) -> Option<ItemIx> {
        self.row_items(vcx)?.get(k).copied().flatten()
    }

    /// Whether row `k` is selected (its list item, or its picked file).
    pub(super) fn row_selected(&self, vcx: &ViewRead<'_>, k: usize) -> bool {
        match self.row_item(vcx, k) {
            Some(item) => vcx.core.sel().is_selected(item),
            None => {
                let file = self.files.get(k).copied();
                !vcx.core.has_selection() && file.is_some_and(|f| self.picked.contains(&f))
            }
        }
    }

    /// Selects row `k`: alone, or (`toggle`, Ctrl) added or removed, or (`range`, Shift) the rows from the last
    /// clicked one to it.
    pub(super) fn select_row(&mut self, vcx: &mut ViewMut<'_>, k: usize, toggle: bool, range: bool) {
        if self.row_items(&vcx.read()).is_none() {
            return;
        }
        let anchor = self.row_anchor.filter(|_| range).unwrap_or(k);
        if !range {
            self.row_anchor = Some(k);
        }
        if !toggle {
            self.clear_selection(vcx);
        }
        for r in anchor.min(k)..=anchor.max(k) {
            let on = !(toggle && self.row_selected(&vcx.read(), r));
            self.set_row(vcx, r, on);
        }
    }

    /// Selects or deselects row `r`; selecting a list item lets the picks go and the other way round.
    fn set_row(&mut self, vcx: &mut ViewMut<'_>, r: usize, on: bool) {
        let Some(item) = self.row_items(&vcx.read()).map(|items| items.get(r).copied().flatten()) else {
            return;
        };
        match item {
            Some(item) => {
                self.picked.clear();
                vcx.core.sel_mut().set(item, on);
                if on {
                    vcx.core.sel_mut().set_cursor(Some(item));
                }
            }
            None => {
                let Some(&file) = self.files.get(r) else { return };
                vcx.core.sel_mut().clear();
                let picked = &mut self.picked;
                picked.retain(|&f| f != file);
                if on {
                    picked.push(file);
                }
            }
        }
    }

    /// Lets the list's selection and the picked files go.
    pub(super) fn clear_selection(&mut self, vcx: &mut ViewMut<'_>) {
        vcx.core.sel_mut().clear();
        self.picked.clear();
    }

    /// Whether files are picked (the caller checks that the list has no selection).
    pub(in crate::list) fn has_picks(&self) -> bool {
        !self.picked.is_empty()
    }

    /// The picked files: path and whether it is a folder (never).
    pub(in crate::list) fn picked_paths(&self) -> Vec<(PathBuf, bool)> {
        let Some(table) = self.list_table() else { return Vec::new() };
        self.picked.iter().map(|&f| (table.path(f), false)).collect()
    }

    /// Esc: the picked files go; returns whether there were some.
    pub(super) fn drop_picks(&mut self) -> bool {
        let had = !self.picked.is_empty();
        self.picked.clear();
        had
    }

    /// The folder of row `k`'s file.
    fn row_folder(&self, k: usize) -> Option<PathBuf> {
        let table = self.list_table()?;
        let &f = self.files.get(k)?;
        Some(table.folder_path(table.files()[f as usize].folder()))
    }

    /// A double click on row `k`'s name: the file opens (one of the list's items as the list opens it, a deeper one
    /// as a picked file).
    pub(super) fn open_row(&mut self, vcx: &mut ViewMut<'_>, k: usize) {
        if self.row_items(&vcx.read()).is_none() {
            return;
        }
        self.select_row(vcx, k, false, false);
        vcx.request(ListRequest::OpenSelected);
    }

    /// A double click on row `k`'s folder line: the tab browses there; a middle click opens it in a new tab.
    pub(super) fn open_folder(&mut self, vcx: &mut ViewMut<'_>, k: usize, new_tab: bool, cx: &mut Context<FileList>) {
        let Some(folder) = self.row_folder(k) else { return };
        if new_tab {
            cx.emit(ListEvent::OpenInNewTab(folder));
        } else {
            vcx.request(ListRequest::Navigate { path: folder, reselect: None });
        }
    }

    /// Where the context menu opens from the keyboard: below the first selected row in view, else below the
    /// keyboard's day.
    pub(in crate::list) fn menu_anchor(&self, vcx: &ViewRead<'_>) -> Option<gpui::Point<gpui::Pixels>> {
        let row = (0..self.files.len()).find(|&k| self.row_selected(vcx, k)).map(|k| self.row_rect(k));
        let rect = row.filter(|r| self.list_area.contains(r.center())).or_else(|| self.day_rect(self.cursor?))?;
        let at = v2(rect.left() + ts::TEXT_PAD, rect.bottom());
        self.area.contains(at).then(|| at.to_point())
    }

    /// Where the rename field of list item `item` goes: over its row's name, at least [`ts::RENAME_MIN`] wide.
    pub(in crate::list) fn rename_rect(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Rect> {
        let k = self.row_items(vcx)?.iter().position(|&i| i == Some(item))?;
        let row = self.row_rect(k);
        let list = self.list_area;
        if !list.contains(row.center()) {
            return None;
        }
        let (h, left) = (m::LIST_ROW_HEIGHT - 4.0, row.left() + 2.0 * ts::TEXT_PAD + ts::SWATCH - 4.0);
        let w = (row.right() - left).max(ts::RENAME_MIN).min(list.right() - left);
        let top = row.top() + ts::LIST_ROW * 0.32 - h / 2.0;
        Some(Rect::from_min_size(v2(left, top), v2(w, h)))
    }

    /// The rectangle a tooltip of `spot` goes over: a day's square, a row.
    pub(super) fn spot_rect(&self, spot: Spot) -> Option<Rect> {
        match spot {
            Spot::Day(d) => self.day_rect(d),
            Spot::Row(k) | Spot::Folder(k) => Some(self.row_rect(k).intersect(self.list_area)),
            Spot::Week(..) | Spot::Month(_) => None,
        }
    }

    /// The tooltip of the hovered square or row: a day's date, its files and their size; a row's path.
    pub(in crate::list) fn tip_text(&self, vcx: &ViewRead<'_>) -> String {
        use crate::format::{size_human, thousands};
        let Some((_, spot)) = self.tip else { return String::new() };
        match spot {
            Spot::Day(day) => {
                let Some(table) = self.table.as_deref() else { return String::new() };
                let count = table.counts(self.kind).get(day);
                let (mut text, mut buf) = (String::new(), String::new());
                filemar_fs::listing::date_format().write_date(calendar::day_start(day), &mut text);
                thousands(u64::from(count.files), &mut buf);
                text.push_str("  ·  ");
                text.push_str(&filemar_i18n::tn!("space.files", count.files as usize, buf));
                if count.files > 0 {
                    size_human(count.bytes, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&buf);
                }
                text
            }
            Spot::Row(k) | Spot::Folder(k) => {
                let Some(items) = self.row_items(vcx) else { return String::new() };
                if let Some(&Some(item)) = items.get(k) {
                    return vcx.item_path(item).to_string_lossy().into_owned();
                }
                let table = self.list_table();
                let path = table.zip(self.files.get(k)).map(|(t, &f)| t.path(f));
                path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
            }
            Spot::Week(..) | Spot::Month(_) => String::new(),
        }
    }
}
