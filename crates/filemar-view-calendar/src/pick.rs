//! What a row of the day list stands for and what is selected. A file directly in the shown folder is one of the
//! list's own items, selected as in every view, so every command works on it. A file in a subfolder is picked like
//! the space views' deeper items: Open, Open file location, Copy path, Copy name and dragging work on it. A pick
//! replaces the list's selection and the other way round. Also the tooltips, where the context menu opens from the
//! keyboard, the rename field over a row, and opening a row or its folder.

use super::Calendar;
use super::Tip;
use crate::theme as ts;
use filemar_fs::listing::{ItemIx, ItemKind};
use filemar_fs::path::Item;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use std::path::PathBuf;

impl Calendar {
    /// Finds the list item of every listed file in the shown folder again after new files or a change of the list.
    pub(super) fn sync_items(&mut self, vcx: &mut ViewMut<'_>) {
        let table = self.list_table().cloned();
        self.days.sync_items(vcx, table, self.slot.arrivals());
    }

    fn row_items(&self, vcx: &ViewRead<'_>) -> Option<&[Option<ItemIx>]> {
        self.days.row_items(vcx)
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
                let file = self.days.files().get(k).copied();
                !vcx.core.has_selection() && file.is_some_and(|f| self.picked.contains(f))
            }
        }
    }

    /// Selects row `k`: alone, or (`toggle`, Ctrl) added or removed, or (`range`, Shift) the rows from the last
    /// clicked one to it.
    pub(super) fn select_row(&mut self, vcx: &mut ViewMut<'_>, k: usize, toggle: bool, range: bool) {
        if self.row_items(&vcx.read()).is_none() {
            return;
        }
        let anchor = self.picked.anchor_for(k, range);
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
                vcx.core.select().set(item, on);
                if on {
                    vcx.core.select().set_cursor(Some(item));
                }
            }
            None => {
                let Some(&file) = self.days.files().get(r) else { return };
                vcx.core.select().clear();
                self.picked.set(file, on);
            }
        }
    }

    /// Lets the list's selection and the picked files go.
    pub(super) fn clear_selection(&mut self, vcx: &mut ViewMut<'_>) {
        vcx.core.select().clear();
        self.picked.clear();
    }

    /// Whether files are picked (the caller checks that the list has no selection).
    pub(crate) fn has_picks(&self) -> bool {
        !self.picked.is_empty()
    }

    /// The picked files.
    pub(crate) fn picked_paths(&self) -> Vec<Item> {
        let Some(table) = self.list_table() else { return Vec::new() };
        self.picked.files().iter().map(|&f| Item::new(table.path(f), ItemKind::File)).collect()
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
        let &f = self.days.files().get(k)?;
        Some(table.folder_path(table.file(f).folder()))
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
    pub(super) fn open_folder(&mut self, vcx: &mut ViewMut<'_>, k: usize, new_tab: bool) {
        let Some(place) = self.row_folder(k).and_then(|folder| vcx.place_at(&folder)) else { return };
        if new_tab {
            vcx.emit(ViewEvent::OpenInNewTab(place));
        } else {
            vcx.request(ListRequest::Navigate { place, reselect: None });
        }
    }

    /// Where the context menu opens from the keyboard: below the first selected row in view, else below the
    /// keyboard's day.
    pub(crate) fn menu_anchor(&self, vcx: &ViewRead<'_>) -> Option<gpui::Point<gpui::Pixels>> {
        let row = (0..self.days.files().len()).find(|&k| self.row_selected(vcx, k)).map(|k| self.rows.row_rect(k));
        let list = self.rows.area();
        let rect =
            row.filter(|r| list.contains(r.center())).or_else(|| self.years.day_rect(self.day_picks.cursor()?))?;
        let at = v2(rect.left() + ts::TEXT_PAD, rect.bottom());
        self.area.contains(at).then(|| at.to_point())
    }

    /// Where the selected rows in view are drawn, else the keyboard's day.
    pub(crate) fn chosen_pieces(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        let list = self.rows.body();
        let selected = (0..self.days.files().len()).filter(|&k| self.row_selected(vcx, k));
        let rows: Vec<Rect> =
            selected.map(|k| self.rows.row_rect(k).intersect(list)).filter(Rect::is_positive).collect();
        if rows.is_empty() {
            self.day_picks.cursor().and_then(|d| self.years.day_rect(d)).into_iter().collect()
        } else {
            rows
        }
    }

    /// Where the rename field of list item `item` goes: over its row's name, at least [`ts::RENAME_MIN`] wide.
    pub(crate) fn field_rect(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Rect> {
        let k = self.row_items(vcx)?.iter().position(|&i| i == Some(item))?;
        let row = self.rows.row_rect(k);
        let list = self.rows.area();
        if !list.contains(row.center()) {
            return None;
        }
        let (h, left) = (m::LIST_ROW_HEIGHT - 4.0, row.left() + 2.0 * ts::TEXT_PAD + ts::SWATCH - 4.0);
        let w = (row.right() - left).max(ts::RENAME_MIN).min(list.right() - left);
        let top = row.top() + ts::LIST_ROW * 0.32 - h / 2.0;
        Some(Rect::from_min_size(v2(left, top), v2(w, h)))
    }

    /// The rectangle `tip` goes over: a day's square, a row.
    pub(super) fn tip_rect(&self, tip: Tip) -> Option<Rect> {
        match tip {
            Tip::Day(d) => self.years.day_rect(d),
            Tip::Row(k) => Some(self.rows.row_rect(k).intersect(self.rows.area())),
        }
    }

    /// The tooltip of the hovered square or row: a day's date, its files and their size; a row's path.
    pub(crate) fn tip_text(&self, vcx: &ViewRead<'_>) -> String {
        use filemar_ui_base::format::{size_human, thousands};
        let Some((_, tip)) = self.hover.tip() else { return String::new() };
        match tip {
            Tip::Day(day) => {
                let Some(table) = self.slot.model() else { return String::new() };
                let count = table.counts(self.kind).get(day);
                let (mut text, mut buf) = (String::new(), String::new());
                vcx.date_format().write_date(day.start(), &mut text);
                thousands(count.files, &mut buf);
                text.push_str("  ·  ");
                text.push_str(&filemar_i18n::tn!("space.files", count.files as usize, buf));
                if count.files > 0 {
                    size_human(count.bytes, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&buf);
                }
                text
            }
            Tip::Row(k) => {
                let Some(items) = self.row_items(vcx) else { return String::new() };
                if let Some(&Some(item)) = items.get(k) {
                    return vcx.item_location(item).map(|f| f.to_string()).unwrap_or_default();
                }
                let table = self.list_table();
                let path = table.zip(self.days.files().get(k)).map(|(t, &f)| t.path(f));
                path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
            }
        }
    }
}
