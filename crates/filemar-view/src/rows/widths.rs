//! Widths of the details view's columns, like Explorer with a master column: the name takes whatever width the
//! others leave, so the columns always fill the list. The others have the width the user gave them (saved per
//! column) or, by default, their auto width (the smallest that keeps their text readable). Dragging a
//! border moves width between its two neighbors.

use super::header::{ColumnWidth, Header, ShownColumn};
use super::list_kind::ListColumns;
use filemar_core::settings::{Column, ColumnWidths};
use filemar_ui_base::theme::metrics as m;

/// Lays out the visible columns into `avail` points: the columns of the folder's look (the status column only in a
/// cloud folder) and, where they belong, the columns that follow from what the list is (`list`). While a border is
/// dragged the list shows the dragged widths.
pub fn arrange(h: &mut Header, columns: &[Column], widths: &ColumnWidths, list: ListColumns, avail: f32) {
    h.cols.clear();
    h.kind = list.kind;
    h.avail = avail;
    let push = |c: Column, h: &mut Header| {
        let saved = || widths.get(c);
        let width = h.live_width(c).or_else(saved).or_else(|| h.auto.width(c)).unwrap_or_else(|| default_width(c));
        h.cols.push(ShownColumn { column: c, x: 0.0, width });
    };
    for &c in columns {
        let own = match c {
            // Shown for what the list is, not for the folder's look.
            Column::Folder | Column::Match | Column::Compare | Column::Checksum => false,
            Column::Status => list.cloud,
            Column::Name
            | Column::Modified
            | Column::Type
            | Column::Size
            | Column::Created
            | Column::Accessed
            | Column::Changed
            | Column::Attributes
            | Column::Dimensions
            | Column::Duration
            | Column::Tags
            | Column::Hash => true,
        };
        if !own {
            continue;
        }
        push(c, h);
        if c == Column::Name {
            if list.comparing {
                push(Column::Compare, h);
            }
            for &extra in list.kind.after_name() {
                push(extra, h);
            }
        }
        if c == Column::Hash
            && let Some(extra) = list.kind.after_hash()
        {
            push(extra, h);
        }
    }
    fit(h);
}

/// The shown widths after the right border of column `c` moved by `delta` points from where it was pressed
/// (`start`: the shown widths at the press). The border is a splitter between `c` and its right neighbor, so the
/// columns keep filling the list: moved right, `c` takes room from the columns to its right, nearest first, down to
/// their smallest width; moved left, `c` shrinks down to its smallest width and its neighbor gets the room. The
/// last column's border (the list's right edge, only a grip while the columns are wider than the list) changes that
/// column alone. The name's width follows from the others when the list is laid out.
pub(super) fn resize(start: &[ColumnWidth], c: Column, delta: f32, out: &mut Vec<ColumnWidth>) {
    out.clear();
    out.extend_from_slice(start);
    let Some(i) = out.iter().position(|e| e.column == c) else {
        return;
    };
    let w0 = start[i].width;
    if i + 1 == out.len() {
        out[i].width = (w0 + delta).max(m::COLUMN_MIN_WIDTH.min(w0));
        return;
    }
    if delta <= 0.0 {
        let shrink = (-delta).min((w0 - m::COLUMN_MIN_WIDTH).max(0.0));
        out[i].width = w0 - shrink;
        out[i + 1].width += shrink;
        return;
    }
    let mut wanted = delta;
    let mut gained = 0.0;
    for e in &mut out[i + 1..] {
        if wanted <= 0.0 {
            break;
        }
        let take = (e.width - m::COLUMN_MIN_WIDTH).clamp(0.0, wanted);
        e.width -= take;
        wanted -= take;
        gained += take;
    }
    out[i].width = w0 + gained;
}

/// Width the fitting first shrinks a column to (names stay readable longest).
fn comfortable_width(c: Column) -> f32 {
    match c {
        Column::Name => 160.0,
        Column::Modified | Column::Created | Column::Accessed | Column::Changed => 110.0,
        Column::Folder | Column::Match => 120.0,
        Column::Type | Column::Dimensions => 80.0,
        Column::Size | Column::Attributes | Column::Duration => 60.0,
        Column::Status => 44.0,
        Column::Compare => 90.0,
        Column::Tags | Column::Hash => 90.0,
        Column::Checksum => 120.0,
    }
}

/// The name takes the width the other columns leave. When they leave less than its comfortable width, they shrink
/// towards their comfortable width, then towards the smallest one, and the name goes down to its smallest width
/// last (only a list narrower than that scrolls). The column being resized keeps the pointer's width. The saved
/// widths stay as they are: a wider list shows them again. Without a name column the columns keep their widths and
/// only shrink to fit.
fn fit(h: &mut Header) {
    let fixed = h.resizing();
    let name = h.cols.iter().position(|e| e.column == Column::Name);
    let others = |h: &Header| -> f32 { h.cols.iter().filter(|e| e.column != Column::Name).map(|e| e.width).sum() };
    let floor = if name.is_some() { comfortable_width(Column::Name) } else { 0.0 };
    let mut over = others(h) + floor - h.avail;
    let stages: [fn(Column) -> f32; 2] = [comfortable_width, |_| m::COLUMN_MIN_WIDTH];
    for floor in stages {
        if over <= 0.0 {
            break;
        }
        let spare = |e: &ShownColumn| match e.column {
            Column::Name => 0.0,
            c if Some(c) == fixed => 0.0,
            c => (e.width - floor(c)).max(0.0),
        };
        let room: f32 = h.cols.iter().map(spare).sum();
        if room <= 0.0 {
            continue;
        }
        let share = (over / room).min(1.0);
        for e in &mut h.cols {
            e.width -= spare(e) * share;
        }
        over -= room * share;
    }
    if let Some(i) = name {
        h.cols[i].width = (h.avail - others(h)).max(m::COLUMN_MIN_WIDTH);
    }
    let mut x = 0.0;
    for e in &mut h.cols {
        e.x = x;
        x += e.width;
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
        Column::Dimensions => 110.0,
        Column::Duration => 80.0,
        Column::Compare => 120.0,
        Column::Tags => 140.0,
        Column::Hash => 150.0,
        Column::Checksum => 300.0,
    }
}
