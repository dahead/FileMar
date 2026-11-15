//! Columns of the details view: arrangement from the settings, and the header – click sorts, dragging a border
//! moves width between its two columns (the name fills the rest), a double click on a border gives the column its
//! auto width again, dragging a header reorders (the others show the insertion point), right-click shows/hides
//! columns ([`ListEvent::ColumnMenu`] with [`FileList::column_menu_entries`]).

mod auto;
mod widths;

pub(super) use widths::{Shown, arrange};

use super::geom::{Rect, V2, v2};
use super::text::{Align, Painter, Size};
use super::{FileList, ListEvent};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::{Column, Settings};
use gpui::{BorrowAppContext as _, Context};

/// Pointer movement before a pressed header starts moving.
const DRAG_THRESHOLD: f32 = 4.0;

#[derive(Default)]
pub(super) struct HeaderState {
    /// Shown columns: (column, x offset from the left content edge, width).
    pub cols: Vec<(Column, f32, f32)>,
    /// Column pressed (x where it was pressed, pointer offset inside it), until released or dragged.
    press: Option<(Column, f32, f32)>,
    /// Column being dragged to a new position, with the pointer offset inside it.
    drag: Option<(Column, f32)>,
    /// Column whose right border is dragged, with the pointer x at the press.
    resize: Option<(Column, f32)>,
    /// The shown widths when the border was pressed.
    start: Vec<(Column, f32)>,
    /// The shown widths while a border is dragged (empty otherwise); they reach the settings on release.
    live: Vec<(Column, f32)>,
    /// The header bar in window coordinates and the x of the content's left edge (last paint).
    pub bar: Rect,
    left: f32,
    /// The trash is shown: "Folder" is the original location, "Date modified" the date of deletion.
    trash: bool,
    /// Width the columns fit into (last paint).
    avail: f32,
    /// The columns' auto widths (measured from their contents).
    pub auto: auto::AutoWidths,
}

impl HeaderState {
    pub fn total_width(&self) -> f32 {
        self.cols.last().map_or(0.0, |&(_, x, w)| x + w)
    }

    /// The pointer is busy with the header (resize or move): the body ignores it.
    pub fn is_busy(&self) -> bool {
        self.press.is_some() || self.drag.is_some() || self.resize.is_some()
    }

    /// The column whose right border is at `p`. The last border is the list's right edge while the columns fill
    /// the list: no grip there.
    fn grip_at(&self, p: V2) -> Option<Column> {
        let fills = self.total_width() <= self.avail + 0.5;
        let n = self.cols.len().saturating_sub(usize::from(fills));
        self.cols[..n].iter().rev().find_map(|&(c, x, w)| {
            let edge = self.left + x + w;
            ((p.x - edge).abs() <= m::COLUMN_GRIP).then_some(c)
        })
    }

    fn column_at(&self, p: V2) -> Option<(Column, f32)> {
        self.cols.iter().find_map(|&(c, x, w)| (p.x >= self.left + x && p.x < self.left + x + w).then_some((c, x)))
    }

    /// Whether the pointer at `p` is on a border grip (resize cursor).
    pub fn on_grip(&self, p: V2) -> bool {
        self.resize.is_some() || (self.bar.contains(p) && self.grip_at(p).is_some())
    }
}

pub(super) fn label(c: Column) -> &'static str {
    match c {
        Column::Name => t("common.name"),
        Column::Modified => t("common.date_modified"),
        Column::Type => t("common.type"),
        Column::Size => t("common.size"),
        Column::Created => t("common.date_created"),
        Column::Accessed => t("common.date_accessed"),
        Column::Changed => t("common.date_changed"),
        Column::Attributes => t("common.attributes"),
        Column::Status => t("list.status"),
        Column::Folder => t("list.folder"),
        Column::Match => t("list.match"),
        Column::Dimensions => t("list.dimensions"),
        Column::Duration => t("list.duration"),
        Column::Compare => t("list.compare_column"),
        Column::Tags => t("common.tags"),
    }
}

/// The header of column `c`; in the trash the folder and date columns say what they hold there.
fn header_label(c: Column, trash: bool) -> &'static str {
    match c {
        Column::Folder if trash => t("list.original_location"),
        Column::Modified if trash => t("list.date_deleted"),
        _ => label(c),
    }
}

fn sort_key(c: Column) -> Option<SortKey> {
    match c {
        Column::Name => Some(SortKey::Name),
        Column::Modified => Some(SortKey::Modified),
        Column::Type => Some(SortKey::Type),
        Column::Size => Some(SortKey::Size),
        Column::Created => Some(SortKey::Created),
        Column::Accessed => Some(SortKey::Accessed),
        Column::Changed => Some(SortKey::Changed),
        Column::Compare => Some(SortKey::Compare),
        Column::Tags => Some(SortKey::Tags),
        Column::Attributes
        | Column::Status
        | Column::Folder
        | Column::Match
        | Column::Dimensions
        | Column::Duration => None,
    }
}

/// Draws the sticky header above the body: `bar` in window coordinates, `left` = x of the content's left edge.
pub(super) fn paint(list: &mut FileList, painter: &mut Painter, bar: Rect, left: f32, pointer: V2, sort: SortKey) {
    let p: &Palette = list.palette;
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
                    header_label(c, h.trash),
                    Size::Body,
                    p.text_secondary,
                )
            });
            if sort_key(c) == Some(sort) {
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
            pt.text(
                v2(ghost.left() + m::CELL_PAD, ghost.center().y),
                Align::Left,
                header_label(c, h.trash),
                Size::Body,
                p.text,
            );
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
    /// Primary press on the header at window position `p` (`clicks`: 2 for a double click); returns whether the
    /// header took it.
    pub(super) fn header_down(&mut self, p: V2, clicks: usize, cx: &mut Context<Self>) -> bool {
        let h = &mut self.header;
        if !h.bar.contains(p) {
            return false;
        }
        if let Some(c) = h.grip_at(p)
            && clicks == 2
        {
            // The column left of the border gets its auto width again; the name fills, so its right neighbor does.
            let i = h.cols.iter().position(|e| e.0 == c).unwrap_or(0);
            let target = if c == Column::Name { h.cols.get(i + 1).map(|e| e.0) } else { Some(c) };
            if let Some(target) = target {
                cx.update_global::<Shared, _>(|s, _| {
                    if s.settings.column_widths.remove(target.id()).is_some() {
                        s.save_settings();
                    }
                });
            }
        } else if let Some(c) = h.grip_at(p) {
            h.resize = Some((c, p.x));
            h.start.clear();
            h.start.extend(h.cols.iter().map(|&(c, _, w)| (c, w)));
            h.live.clear();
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
        if let Some((c, x0)) = h.resize {
            let width = |live: &[(Column, f32)]| live.iter().find(|e| e.0 == c).map(|e| e.1);
            let before = width(&h.live);
            widths::resize(&h.start, c, p.x - x0, &mut h.live);
            // This list follows the pointer; the settings (and with them every other list) change on release.
            if width(&h.live) != before {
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

    /// Primary release: a click sorts, a moved column lands in its new place, a resize saves the widths it changed
    /// (not the name's: it fills the rest).
    pub(super) fn header_up(&mut self, p: V2, cx: &mut Context<Self>) -> bool {
        let h = &mut self.header;
        if h.resize.take().is_some() {
            if !h.live.is_empty() {
                let (live, start) = (&h.live, &h.start);
                let changed = live.iter().filter(|&&(c, w)| {
                    c != Column::Name && start.iter().find(|e| e.0 == c).is_none_or(|e| (e.1 - w).abs() > 0.01)
                });
                cx.update_global::<Shared, _>(|s, _| {
                    for &(c, w) in changed {
                        match s.settings.column_widths.get_mut(c.id()) {
                            Some(saved) => *saved = w,
                            None => _ = s.settings.column_widths.insert(c.id().to_owned(), w),
                        }
                    }
                    s.save_settings();
                });
                h.live.clear();
            }
            return true;
        }
        if let Some((c, ..)) = h.press.take() {
            if let Some(key) = sort_key(c) {
                // This list sorts; new tabs start with the same order (like FileMan).
                let sort = self.sort.clicked(key);
                self.set_sort(sort, cx);
                // Sorting by compare marks belongs to this comparison, not to new tabs.
                if key != SortKey::Compare {
                    cx.update_global::<Shared, _>(|s, _| {
                        s.settings.sort = sort;
                        s.save_settings();
                    });
                }
            }
            return true;
        }
        if let Some((c, _)) = h.drag.take() {
            let left = h.left;
            let slot = h.cols.iter().take_while(|&&(_, x, w)| left + x + w / 2.0 < p.x).count();
            let cols = h.cols.clone();
            cx.update_global::<Shared, _>(|s, _| {
                move_column(&mut s.settings, &cols, c, slot);
                s.save_settings();
            });
            cx.notify();
            return true;
        }
        false
    }

    /// Entries of the column menu (right click on the header): every column with a check mark, the file's own
    /// columns first, then media, then the cloud sync state, separated by kind; Name stays.
    pub fn column_menu_entries(&self, cx: &gpui::App) -> Vec<MenuEntry> {
        let settings = &Shared::get(cx).settings;
        let mut entries = Vec::with_capacity(Column::ALL.len() + 2);
        for (i, &c) in Column::ALL.iter().enumerate() {
            if i > 0 && Column::ALL[i - 1].group() != c.group() {
                entries.push(MenuEntry::Separator);
            }
            let on = settings.columns.contains(&c);
            let text = match c {
                Column::Status => t("list.status_cloud_folders"),
                _ => label(c),
            };
            entries.push(
                MenuEntry::item(text, move |_, cx| {
                    cx.update_global::<Shared, _>(|s, _| {
                        if on {
                            s.settings.columns.retain(|&x| x != c);
                        } else {
                            s.settings.columns.push(c);
                        }
                        s.save_settings();
                    });
                })
                .checked(on)
                .enabled(c != Column::Name),
            );
        }
        entries
    }
}

/// Moves column `c` before the shown column at `slot` (or to the end).
fn move_column(settings: &mut Settings, shown: &[(Column, f32, f32)], c: Column, slot: usize) {
    let from = shown.iter().position(|e| e.0 == c).unwrap_or(0);
    let target = if slot > from { slot - 1 } else { slot };
    let before = shown.iter().map(|e| e.0).filter(|&x| x != c).nth(target);
    settings.columns.retain(|&x| x != c);
    match before.and_then(|b| settings.columns.iter().position(|&x| x == b)) {
        Some(pos) => settings.columns.insert(pos, c),
        None => settings.columns.push(c),
    }
}
