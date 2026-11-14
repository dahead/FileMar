//! Columns of the details view: arrangement from the settings, and the header – click sorts, dragging a border
//! resizes, dragging a header reorders (the others show the insertion point), right-click shows/hides columns
//! ([`ListEvent::ColumnMenu`] with [`FileList::column_menu_entries`]).

use super::geom::{Rect, V2, v2};
use super::text::{Align, Painter, Size};
use super::{FileList, ListEvent, Scope};
use crate::plugins::folders::FolderMarks;
use crate::plugins::view::PluginColumn;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use filemar_core::i18n::t;
use filemar_core::listing::sort::{SortKey, SortOrder};
use filemar_core::settings::{Column, Settings};
use gpui::{BorrowAppContext as _, Context};
use std::sync::Arc;

/// A shown column: built in, or a plugin's (by [`PluginColumn::serial`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Col {
    Std(Column),
    Plugin(u32),
}

/// Pointer movement before a pressed header starts moving.
const DRAG_THRESHOLD: f32 = 4.0;

#[derive(Default)]
pub(super) struct HeaderState {
    /// Shown columns: (column, x offset from the left content edge, width).
    pub cols: Vec<(Col, f32, f32)>,
    /// The running plugins' columns (shared with `Plugins::view`); [`Col::Plugin`] names one of them.
    pub plugin_columns: Arc<[PluginColumn]>,
    /// Column pressed (x where it was pressed, pointer offset inside it), until released or dragged.
    press: Option<(Col, f32, f32)>,
    /// Column being dragged to a new position, with the pointer offset inside it.
    drag: Option<(Col, f32)>,
    /// Column whose right border is dragged (pointer x and width at the start).
    resize: Option<(Col, f32, f32)>,
    /// The width of the resized column while its border is dragged; it reaches the settings on release.
    live_width: Option<f32>,
    /// The header bar in window coordinates and the x of the content's left edge (last paint).
    pub bar: Rect,
    left: f32,
    /// The trash is shown: "Folder" is the original location, "Date modified" the date of deletion.
    trash: bool,
}

impl HeaderState {
    pub fn total_width(&self) -> f32 {
        self.cols.last().map_or(0.0, |&(_, x, w)| x + w)
    }

    /// The pointer is busy with the header (resize or move): the body ignores it.
    pub fn is_busy(&self) -> bool {
        self.press.is_some() || self.drag.is_some() || self.resize.is_some()
    }

    /// The plugin column with this serial.
    pub fn plugin(&self, serial: u32) -> Option<&PluginColumn> {
        self.plugin_columns.iter().find(|c| c.serial == serial)
    }

    /// The settings' key of `c` (widths).
    fn key(&self, c: Col) -> Option<&str> {
        match c {
            Col::Std(c) => Some(c.id()),
            Col::Plugin(serial) => self.plugin(serial).map(|p| p.key.as_str()),
        }
    }

    /// The settings key of a shown column (self-test).
    pub fn bench_key(&self, c: Col) -> String {
        self.key(c).unwrap_or_default().to_owned()
    }

    fn label(&self, c: Col) -> &str {
        match c {
            Col::Std(c) => header_label(c, self.trash),
            Col::Plugin(serial) => self.plugin(serial).map_or("", |p| p.title.as_ref()),
        }
    }

    fn grip_at(&self, p: V2) -> Option<(Col, f32)> {
        self.cols.iter().rev().find_map(|&(c, x, w)| {
            let edge = self.left + x + w;
            ((p.x - edge).abs() <= m::COLUMN_GRIP).then_some((c, w))
        })
    }

    fn column_at(&self, p: V2) -> Option<(Col, f32)> {
        self.cols.iter().find_map(|&(c, x, w)| (p.x >= self.left + x && p.x < self.left + x + w).then_some((c, x)))
    }

    /// Whether the pointer at `p` is on a border grip (resize cursor).
    pub fn on_grip(&self, p: V2) -> bool {
        self.resize.is_some() || (self.bar.contains(p) && self.grip_at(p).is_some())
    }
}

/// What decides which columns show besides the settings.
pub(super) struct Shown<'a> {
    pub cloud: bool,
    pub search: Option<Scope>,
    pub trash: bool,
    /// A plugin's virtual folder that shows each item's folder.
    pub folder_column: bool,
    /// The plugins' data of the folder: a plugin's columns show where it has data.
    pub marks: Option<&'a FolderMarks>,
    /// A level of a virtual file system: its plugin and the columns its answer lists – exactly those are shown, in
    /// that order (the user's column choice does not apply there).
    pub vfs: Option<(&'a str, &'a [String])>,
}

/// Lays out the visible columns (the status column only in cloud folders; search results
/// get "Folder" and, for a full-text search, "Match" right after the name; the trash gets the original location;
/// plugin columns where their plugin has data, after the built-in column the user put them behind, else at the
/// end).
pub(super) fn arrange(h: &mut HeaderState, settings: &Settings, plugins: &Arc<[PluginColumn]>, shown: &Shown<'_>) {
    h.cols.clear();
    h.trash = shown.trash;
    if !Arc::ptr_eq(&h.plugin_columns, plugins) {
        h.plugin_columns = plugins.clone();
    }
    let mut x = 0.0;
    let mut push = |c: Col, h: &mut HeaderState| {
        let live = h.resize.filter(|r| r.0 == c).and(h.live_width);
        let saved = || h.key(c).and_then(|k| settings.column_widths.get(k).copied());
        let w = live.or_else(saved).unwrap_or_else(|| default_width(c, h));
        h.cols.push((c, x, w));
        x += w;
    };
    if let Some((plugin, listed)) = shown.vfs {
        for name in listed {
            let col = match name.strip_prefix(filemar_plugin_api::abi::COLUMN_PLUGIN_PREFIX) {
                Some(id) => plugins.iter().find(|p| p.plugin == plugin && p.id == id).map(|p| Col::Plugin(p.serial)),
                None => vfs_column(name).map(Col::Std),
            };
            if let Some(col) = col {
                push(col, h);
            }
        }
        return;
    }
    let visible = |p: &PluginColumn| {
        shown.marks.is_some_and(|m| m.has(&p.plugin)) && !settings.hidden_plugin_columns.contains(&p.key)
    };
    let after = |p: &PluginColumn| settings.plugin_column_after.get(&p.key).map(String::as_str);
    let (search, trash) = (shown.search, shown.trash);
    for &c in &settings.columns {
        match c {
            Column::Status if !shown.cloud => continue,
            Column::Folder | Column::Match => continue,
            _ => push(Col::Std(c), h),
        }
        if c == Column::Name && (trash || shown.folder_column) {
            push(Col::Std(Column::Folder), h);
        }
        if c == Column::Name && search.is_some() {
            if search == Some(Scope::Contents) {
                push(Col::Std(Column::Match), h);
            }
            push(Col::Std(Column::Folder), h);
        }
        for p in plugins.iter().filter(|p| visible(p) && after(p) == Some(c.id())) {
            push(Col::Plugin(p.serial), h);
        }
    }
    for p in plugins.iter().filter(|p| visible(p)) {
        if !h.cols.iter().any(|&(c, ..)| c == Col::Plugin(p.serial)) {
            push(Col::Plugin(p.serial), h);
        }
    }
}

/// A built-in column as an answer of a virtual file system names it.
fn vfs_column(name: &str) -> Option<Column> {
    Some(match name {
        "name" => Column::Name,
        "size" => Column::Size,
        "modified" => Column::Modified,
        "created" => Column::Created,
        "type" => Column::Type,
        "folder" => Column::Folder,
        _ => return None,
    })
}

fn default_width(c: Col, h: &HeaderState) -> f32 {
    let c = match c {
        Col::Std(c) => c,
        Col::Plugin(serial) => return h.plugin(serial).map_or(0.0, |p| p.width).max(m::COLUMN_MIN_WIDTH).max(80.0),
    };
    match c {
        Column::Name => 320.0,
        Column::Modified | Column::Created | Column::Accessed | Column::Changed => 150.0,
        Column::Type => 160.0,
        Column::Size => 100.0,
        Column::Attributes => 90.0,
        Column::Status => 64.0,
        Column::Folder => 260.0,
        Column::Match => 360.0,
    }
}

pub(super) fn label(c: Column) -> &'static str {
    match c {
        Column::Name => t("Name"),
        Column::Modified => t("Date modified"),
        Column::Type => t("Type"),
        Column::Size => t("Size"),
        Column::Created => t("Date created"),
        Column::Accessed => t("Date accessed"),
        Column::Changed => t("Date changed"),
        Column::Attributes => t("Attributes"),
        Column::Status => t("Status"),
        Column::Folder => t("Folder"),
        Column::Match => t("Match"),
    }
}

/// The header of column `c`; in the trash the folder and date columns say what they hold there.
fn header_label(c: Column, trash: bool) -> &'static str {
    match c {
        Column::Folder if trash => t("Original location"),
        Column::Modified if trash => t("Date deleted"),
        _ => label(c),
    }
}

fn sort_key(c: Col) -> Option<SortKey> {
    let Col::Std(c) = c else { return None };
    match c {
        Column::Name => Some(SortKey::Name),
        Column::Modified => Some(SortKey::Modified),
        Column::Type => Some(SortKey::Type),
        Column::Size => Some(SortKey::Size),
        Column::Created => Some(SortKey::Created),
        Column::Accessed => Some(SortKey::Accessed),
        Column::Changed => Some(SortKey::Changed),
        Column::Attributes | Column::Status | Column::Folder | Column::Match => None,
    }
}

/// Draws the sticky header above the body: `bar` in window coordinates, `left` = x of the content's left edge.
pub(super) fn paint(list: &mut FileList, painter: &mut Painter, bar: Rect, left: f32, pointer: V2, sort: SortKey) {
    let p: &Palette = list.palette;
    let plugin_sorted = list.plugin_sort.as_deref();
    let h = &mut list.header;
    h.bar = bar;
    h.left = left;
    painter.rect(bar, 0.0, p.content);
    painter.rect(Rect::from_min_max(v2(bar.left(), bar.bottom() - 1.0), bar.max), 0.0, p.divider);
    let descending = list.sort.descending;
    let hover = (bar.contains(pointer) && h.drag.is_none() && h.resize.is_none()).then(|| h.column_at(pointer));
    painter.clipped(bar, |pt| {
        for &(c, x, w) in &h.cols {
            let rect = Rect::from_min_size(v2(left + x, bar.top()), v2(w, m::LIST_HEADER_HEIGHT));
            let pressed = h.press.is_some_and(|(pc, ..)| pc == c) || h.drag.is_some_and(|(d, _)| d == c);
            let fill = if pressed {
                Some(mix(p.content, p.text, 0.10))
            } else if hover.flatten().is_some_and(|(hc, _)| hc == c) {
                Some(mix(p.content, p.text, 0.05))
            } else {
                None
            };
            if let Some(fill) = fill {
                pt.rect(rect.shrink2(v2(1.0, 2.0)), m::RADIUS_CONTROL as f32, fill);
            }
            let text_clip = rect.shrink2(v2(2.0, 0.0)).intersect(bar);
            pt.clipped(text_clip, |pt| {
                pt.text(
                    v2(rect.left() + m::CELL_PAD, rect.center().y),
                    Align::Left,
                    h.label(c),
                    Size::Body,
                    p.text_secondary,
                )
            });
            let sorted = match c {
                Col::Plugin(serial) => {
                    plugin_sorted.is_some() && h.plugin(serial).map(|c| c.key.as_str()) == plugin_sorted
                }
                Col::Std(_) => plugin_sorted.is_none() && sort_key(c) == Some(sort),
            };
            if sorted {
                sort_arrow(pt, v2(rect.center().x, rect.top() + 6.0), descending, p);
            }
            let line =
                Rect::from_min_max(v2(rect.right() - 1.0, rect.top() + 7.0), v2(rect.right(), rect.bottom() - 7.0));
            pt.rect(line, 0.0, p.divider);
        }
        if let Some((c, grab)) = h.drag {
            let slot = h.cols.iter().take_while(|&&(_, x, w)| left + x + w / 2.0 < pointer.x).count();
            let marker = h.cols.get(slot).map_or(left + h.total_width(), |&(_, x, _)| left + x);
            pt.rect(Rect::from_min_max(v2(marker - 1.0, bar.top()), v2(marker + 1.0, bar.bottom())), 0.0, p.accent);
            let w = h.cols.iter().find(|e| e.0 == c).map_or(100.0, |e| e.2);
            let ghost = Rect::from_min_size(v2(pointer.x - grab, bar.top() + 2.0), v2(w, m::LIST_HEADER_HEIGHT - 4.0));
            pt.rect(ghost, m::RADIUS_CONTROL as f32, super::text::faded(p.popup, 0.92));
            pt.stroke(ghost, m::RADIUS_CONTROL as f32, 1.0, p.divider);
            pt.text(v2(ghost.left() + m::CELL_PAD, ghost.center().y), Align::Left, h.label(c), Size::Body, p.text);
        }
    });
}

/// Explorer-style sort indicator: a small chevron at the top center of the header cell.
fn sort_arrow(painter: &mut Painter, center: V2, descending: bool, p: &Palette) {
    let dy = if descending { 2.0 } else { -2.0 };
    let points = [center + v2(-4.0, -dy), center + v2(0.0, dy), center + v2(4.0, -dy)];
    painter.polyline(&points, 1.2, p.text_tertiary);
}

impl FileList {
    /// Primary press on the header at window position `p`; returns whether the header took it.
    pub(super) fn header_down(&mut self, p: V2, cx: &mut Context<Self>) -> bool {
        let h = &mut self.header;
        if !h.bar.contains(p) {
            return false;
        }
        if let Some((c, w)) = h.grip_at(p) {
            h.resize = Some((c, p.x, w));
            h.live_width = None;
        } else if let Some((c, x)) = h.column_at(p) {
            h.press = Some((c, p.x, p.x - (h.left + x)));
        }
        cx.notify();
        true
    }

    /// Right press on the header: the column menu.
    pub(super) fn header_menu(&mut self, p: V2, cx: &mut Context<Self>) -> bool {
        if !self.header.bar.contains(p) {
            return false;
        }
        cx.emit(ListEvent::ColumnMenu(p.to_point()));
        true
    }

    /// Pointer moved with the primary button down; returns whether the header has the pointer.
    pub(super) fn header_drag(&mut self, p: V2, cx: &mut Context<Self>) -> bool {
        let h = &mut self.header;
        if let Some((_, x0, w0)) = h.resize {
            let width = (w0 + p.x - x0).max(m::COLUMN_MIN_WIDTH);
            // This list follows the pointer; the settings (and with them every other list) change on release.
            if h.live_width != Some(width) {
                h.live_width = Some(width);
                cx.notify();
            }
            return true;
        }
        if let Some((c, x0, grab)) = h.press
            && (p.x - x0).abs() >= DRAG_THRESHOLD
        {
            h.press = None;
            h.drag = Some((c, grab));
        }
        if h.drag.is_some() || h.press.is_some() {
            cx.notify();
            return true;
        }
        false
    }

    /// Primary release: a click sorts, a moved column lands in its new place, a resize is saved.
    pub(super) fn header_up(&mut self, p: V2, cx: &mut Context<Self>) -> bool {
        let h = &mut self.header;
        if let Some((c, ..)) = h.resize.take() {
            if let (Some(width), Some(key)) = (h.live_width.take(), h.key(c).map(str::to_owned)) {
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings.column_widths.insert(key, width);
                    s.save_settings();
                });
            }
            return true;
        }
        if let Some((c, ..)) = h.press.take() {
            if let Col::Plugin(serial) = c
                && let Some(column) = h.plugin(serial).filter(|c| c.sort)
            {
                let key = column.key.clone();
                self.click_plugin_sort(&key, cx);
                return true;
            }
            if let Some(key) = sort_key(c) {
                // This list sorts; new tabs start with the same order (like FileMan).
                let sort = if self.plugin_sort().is_some() {
                    // From a plugin column back to a built-in one: it starts in its own direction.
                    self.end_plugin_sort();
                    self.sort = SortOrder { key, descending: key.starts_descending() };
                    self.resort();
                    cx.notify();
                    self.sort
                } else {
                    let sort = self.sort.clicked(key);
                    self.set_sort(sort, cx);
                    sort
                };
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings.sort = sort;
                    s.save_settings();
                });
            }
            return true;
        }
        if let Some((c, _)) = h.drag.take() {
            let left = h.left;
            let slot = h.cols.iter().take_while(|&&(_, x, w)| left + x + w / 2.0 < p.x).count();
            let cols = h.cols.clone();
            let plugins = h.plugin_columns.clone();
            cx.update_global::<Shared, _>(|s, _| {
                super::column_menu::move_column(&mut s.settings, &cols, &plugins, c, slot);
                s.save_settings();
            });
            cx.notify();
            return true;
        }
        false
    }
}
