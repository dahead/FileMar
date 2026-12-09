//! Widths of the details view's columns, like Explorer with a master column: the name takes whatever width the
//! others leave, so the columns always fill the list. The others have the width the user gave them (saved per
//! column) or, by default, their auto width (the smallest that keeps their text readable). Dragging a
//! border moves width between its two neighbors.

use super::header::{ColumnWidth, Header, ShownColumn};
use super::list_kind::ListColumns;
use crate::columns::{ColumnRegistry, ColumnSpec, Placement};
use filemar_core::settings::{ColumnId, ColumnWidths};
use filemar_ui_base::theme::metrics as m;

/// Lays out the visible columns into `avail` points: the columns of the folder's look that `registry` describes and
/// whose place allows them in this list (the status column only in a cloud folder), each followed by the columns
/// its description places after it for what the list is (`list`). While a border is dragged the list shows the
/// dragged widths.
pub fn arrange(
    h: &mut Header,
    registry: &ColumnRegistry,
    columns: &[ColumnId],
    widths: &ColumnWidths,
    list: ListColumns,
    avail: f32,
) {
    h.cols.clear();
    h.kind = list.kind;
    h.avail = avail;
    let push = |spec: &'static ColumnSpec, h: &mut Header| {
        let c = spec.id;
        let saved = || widths.get(c);
        let width = h.live_width(c).or_else(saved).or_else(|| h.auto.width(c)).unwrap_or(spec.widths.default);
        h.cols.push(ShownColumn { column: c, spec, x: 0.0, width });
    };
    for &c in columns {
        let Some(spec) = registry.get(c) else { continue };
        if !matches!(spec.placement, Placement::Look { when } if when(list)) {
            continue;
        }
        push(spec, h);
        for follower in registry.followers(c, list) {
            push(follower, h);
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
pub(super) fn resize(start: &[ColumnWidth], c: ColumnId, delta: f32, out: &mut Vec<ColumnWidth>) {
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

/// The name takes the width the other columns leave. When they leave less than its comfortable width, they shrink
/// towards their comfortable width, then towards the smallest one, and the name goes down to its smallest width
/// last (only a list narrower than that scrolls). The column being resized keeps the pointer's width. The saved
/// widths stay as they are: a wider list shows them again. Without a name column the columns keep their widths and
/// only shrink to fit.
fn fit(h: &mut Header) {
    let fixed = h.resizing();
    let name = h.cols.iter().position(|e| e.column == ColumnId::NAME);
    let others = |h: &Header| -> f32 { h.cols.iter().filter(|e| e.column != ColumnId::NAME).map(|e| e.width).sum() };
    let floor = name.map_or(0.0, |i| h.cols[i].spec.widths.comfortable);
    let mut over = others(h) + floor - h.avail;
    let stages: [fn(&ColumnSpec) -> f32; 2] = [|spec| spec.widths.comfortable, |_| m::COLUMN_MIN_WIDTH];
    for floor in stages {
        if over <= 0.0 {
            break;
        }
        let spare = |e: &ShownColumn| {
            if e.column == ColumnId::NAME || Some(e.column) == fixed { 0.0 } else { (e.width - floor(e.spec)).max(0.0) }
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
