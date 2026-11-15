//! Columns of the details view: arrangement from the settings, and the header – click sorts, dragging a border
//! resizes, dragging a header reorders (the others show the insertion point), right-click shows/hides columns
//! ([`ListEvent::ColumnMenu`] with [`FileList::column_menu_entries`]).

use super::geom::{Rect, V2, v2};
use super::text::{Align, Painter, Size};
use super::{FileList, ListEvent, Scope};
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
    /// Column whose right border is dragged (pointer x and width at the start).
    resize: Option<(Column, f32, f32)>,
    /// The width of the resized column while its border is dragged; it reaches the settings on release.
    live_width: Option<f32>,
    /// The header bar in window coordinates and the x of the content's left edge (last paint).
    pub bar: Rect,
    left: f32,
    /// The trash is shown: "Folder" is the original location, "Date modified" the date of deletion.
    trash: bool,
    /// Width the columns fit into (last paint).
    avail: f32,
}

impl HeaderState {
    pub fn total_width(&self) -> f32 {
        self.cols.last().map_or(0.0, |&(_, x, w)| x + w)
    }

    /// The pointer is busy with the header (resize or move): the body ignores it.
    pub fn is_busy(&self) -> bool {
        self.press.is_some() || self.drag.is_some() || self.resize.is_some()
    }

    fn grip_at(&self, p: V2) -> Option<(Column, f32)> {
        self.cols.iter().rev().find_map(|&(c, x, w)| {
            let edge = self.left + x + w;
            ((p.x - edge).abs() <= m::COLUMN_GRIP).then_some((c, w))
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

/// What decides which columns are shown besides the settings.
pub(super) struct Shown {
    pub cloud: bool,
    pub git: bool,
    pub search: Option<Scope>,
    pub trash: bool,
}

/// Lays out the visible columns into `avail` points (the status column only in cloud folders, Git only in
/// repositories; search results get "Folder" and, for a full-text search, "Match" right after the name; the trash
/// gets the original location).
pub(super) fn arrange(h: &mut HeaderState, settings: &Settings, shown: Shown, avail: f32) {
    let Shown { cloud, git, search, trash } = shown;
    h.cols.clear();
    h.trash = trash;
    h.avail = avail;
    let mut x = 0.0;
    let mut push = |c: Column, h: &mut HeaderState| {
        let live = h.resize.filter(|r| r.0 == c).and(h.live_width);
        let saved = || settings.column_widths.get(c.id()).copied();
        let w = live.or_else(saved).unwrap_or_else(|| default_width(c));
        h.cols.push((c, x, w));
        x += w;
    };
    for &c in &settings.columns {
        match c {
            Column::Status if !cloud => continue,
            Column::Git if !git => continue,
            Column::Folder | Column::Match => continue,
            _ => push(c, h),
        }
        if c == Column::Name && trash {
            push(Column::Folder, h);
        }
        if c == Column::Name && search.is_some() {
            if search == Some(Scope::Contents) {
                push(Column::Match, h);
            }
            push(Column::Folder, h);
        }
    }
    fit(h);
}

/// Width the fitting first shrinks a column to (names stay readable longest).
fn comfortable_width(c: Column) -> f32 {
    match c {
        Column::Name => 160.0,
        Column::Modified | Column::Created | Column::Accessed | Column::Changed => 110.0,
        Column::Folder | Column::Match => 120.0,
        Column::Type | Column::Dimensions => 80.0,
        Column::Size | Column::Attributes | Column::Duration => 60.0,
        Column::Status | Column::Git => 44.0,
    }
}

/// Shrinks the shown columns until they fit the width, so none lies hidden past the right edge: first the name
/// down to its comfortable width, then every column towards its comfortable width, then towards the smallest one
/// (only a window narrower than that scrolls). The column being resized keeps the pointer's width. The saved widths
/// stay as they are: a wider window shows them again.
fn fit(h: &mut HeaderState) {
    let fixed = h.resize.map(|r| r.0);
    let mut over = h.total_width() - h.avail;
    let stages: [fn(Column) -> Option<f32>; 3] = [
        |c| (c == Column::Name).then(|| comfortable_width(c)),
        |c| Some(comfortable_width(c)),
        |_| Some(m::COLUMN_MIN_WIDTH),
    ];
    for floor in stages {
        if over <= 0.0 {
            break;
        }
        let spare = |&(c, _, w): &(Column, f32, f32)| match floor(c) {
            Some(f) if Some(c) != fixed => (w - f).max(0.0),
            _ => 0.0,
        };
        let room: f32 = h.cols.iter().map(spare).sum();
        if room <= 0.0 {
            continue;
        }
        let share = (over / room).min(1.0);
        for e in &mut h.cols {
            e.2 -= spare(e) * share;
        }
        over -= room * share;
    }
    let mut x = 0.0;
    for e in &mut h.cols {
        e.1 = x;
        x += e.2;
    }
}

fn default_width(c: Column) -> f32 {
    match c {
        Column::Name => 320.0,
        Column::Modified | Column::Created | Column::Accessed | Column::Changed => 150.0,
        Column::Type => 160.0,
        Column::Size => 100.0,
        Column::Attributes => 90.0,
        Column::Status => 64.0,
        Column::Folder => 260.0,
        Column::Match => 360.0,
        Column::Git => 44.0,
        Column::Dimensions => 110.0,
        Column::Duration => 80.0,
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
        Column::Git => t("Git"),
        Column::Dimensions => t("Dimensions"),
        Column::Duration => t("Duration"),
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

fn sort_key(c: Column) -> Option<SortKey> {
    match c {
        Column::Name => Some(SortKey::Name),
        Column::Modified => Some(SortKey::Modified),
        Column::Type => Some(SortKey::Type),
        Column::Size => Some(SortKey::Size),
        Column::Created => Some(SortKey::Created),
        Column::Accessed => Some(SortKey::Accessed),
        Column::Changed => Some(SortKey::Changed),
        Column::Attributes
        | Column::Status
        | Column::Folder
        | Column::Match
        | Column::Git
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
        if let Some((c, x0, w0)) = h.resize {
            // The other columns still fit beside it at their smallest width.
            let others = h.cols.iter().filter(|e| e.0 != c).count() as f32 * m::COLUMN_MIN_WIDTH;
            let width = (w0 + p.x - x0).min(h.avail - others).max(m::COLUMN_MIN_WIDTH);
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
            if let Some(width) = h.live_width.take() {
                let key = c.id().to_owned();
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings.column_widths.insert(key, width);
                    s.save_settings();
                });
            }
            return true;
        }
        if let Some((c, ..)) = h.press.take() {
            if let Some(key) = sort_key(c) {
                // This list sorts; new tabs start with the same order (like FileMan).
                let sort = self.sort.clicked(key);
                self.set_sort(sort, cx);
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
            cx.update_global::<Shared, _>(|s, _| {
                move_column(&mut s.settings, &cols, c, slot);
                s.save_settings();
            });
            cx.notify();
            return true;
        }
        false
    }

    /// Entries of the column menu (right click on the header): every column with a check mark; Name stays.
    pub fn column_menu_entries(&self, cx: &gpui::App) -> Vec<MenuEntry> {
        let settings = &Shared::get(cx).settings;
        Column::ALL
            .iter()
            .map(|&c| {
                let on = settings.columns.contains(&c);
                let text = match c {
                    Column::Status => t("Status (cloud folders)"),
                    Column::Git => t("Git (repositories)"),
                    _ => label(c),
                };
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
                .enabled(c != Column::Name)
            })
            .collect()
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

#[cfg(test)]
mod tests {
    use super::{Column, HeaderState, comfortable_width, fit};

    fn header(widths: &[(Column, f32)], avail: f32) -> HeaderState {
        let mut x = 0.0;
        let cols = widths
            .iter()
            .map(|&(c, w)| {
                x += w;
                (c, x - w, w)
            })
            .collect();
        HeaderState { cols, avail, ..Default::default() }
    }

    #[test]
    fn wide_columns_shrink_until_the_last_one_is_visible() {
        let mut h = header(&[(Column::Name, 750.0), (Column::Modified, 390.0), (Column::Size, 100.0)], 600.0);
        h.cols.push((Column::Git, 1240.0, 44.0));
        fit(&mut h);
        assert!((h.total_width() - 600.0).abs() < 0.01, "{}", h.total_width());
        assert_eq!(h.cols[3].2, 44.0, "Git is already at its comfortable width");
        assert!(h.cols[0].2 >= comfortable_width(Column::Name) - 0.01);
    }

    #[test]
    fn the_name_gives_way_first_and_fitting_columns_stay() {
        let mut h = header(&[(Column::Name, 700.0), (Column::Size, 100.0)], 600.0);
        fit(&mut h);
        assert_eq!((h.cols[0].2, h.cols[1].2), (500.0, 100.0));
        assert_eq!(h.cols[1].1, 500.0);
        let mut roomy = header(&[(Column::Name, 300.0), (Column::Size, 100.0)], 600.0);
        fit(&mut roomy);
        assert_eq!(roomy.total_width(), 400.0);
    }
}
