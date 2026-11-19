//! Widths of the details view's columns, like Explorer with a master column: the name takes whatever width the
//! others leave, so the columns always fill the list. The others have the width the user gave them (saved per
//! column) or, by default, their auto width (the smallest that keeps their text readable, `auto.rs`). Dragging a
//! border moves width between its two neighbors.

use super::HeaderState;
use crate::list::Scope;
use crate::theme::metrics as m;
use filemar_core::settings::Column;
use std::collections::BTreeMap;

/// What decides which columns are shown besides the folder's look.
pub(crate) struct Shown {
    pub cloud: bool,
    pub search: Option<Scope>,
    /// Comparing the two lists: the compare column right after the name.
    pub compare: bool,
    pub trash: bool,
    /// A tag view or a compare result: its items lie in many folders (the Folder column).
    pub tagged: bool,
    /// Checksums were computed in a compare result (the Checksum column after the hash).
    pub checksums: bool,
}

/// Lays out the visible columns into `avail` points (the status column only in cloud folders; search
/// results get "Folder" and, for a full-text search, "Match" right after the name; the trash
/// gets the original location; comparing the two lists the compare mark). While a border is dragged the list shows the dragged widths.
pub(crate) fn arrange(
    h: &mut HeaderState,
    columns: &[Column],
    widths: &BTreeMap<String, f32>,
    shown: Shown,
    avail: f32,
) {
    let Shown { cloud, search, trash, tagged, compare, checksums } = shown;
    h.cols.clear();
    h.trash = trash;
    h.avail = avail;
    let push = |c: Column, h: &mut HeaderState| {
        let live = h.live.iter().find(|e| e.0 == c).map(|e| e.1);
        let saved = || widths.get(c.id()).copied();
        let w = live.or_else(saved).unwrap_or_else(|| h.auto.width(c).unwrap_or_else(|| default_width(c)));
        h.cols.push((c, 0.0, w));
    };
    for &c in columns {
        match c {
            Column::Status if !cloud => continue,
            Column::Folder | Column::Match | Column::Compare | Column::Checksum => continue,
            _ => push(c, h),
        }
        if c == Column::Hash && checksums {
            push(Column::Checksum, h);
        }
        if c == Column::Name && compare {
            push(Column::Compare, h);
        }
        if c == Column::Name && (trash || tagged) {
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

/// The shown widths after the right border of column `c` moved by `delta` points from where it was pressed
/// (`start`: the shown widths at the press). The border is a splitter between `c` and its right neighbor, so the
/// columns keep filling the list: moved right, `c` takes room from the columns to its right, nearest first, down to
/// their smallest width; moved left, `c` shrinks down to its smallest width and its neighbor gets the room. The
/// last column's border (the list's right edge, only a grip while the columns are wider than the list) changes that
/// column alone. The name's width follows from the others when the list is laid out.
pub(super) fn resize(start: &[(Column, f32)], c: Column, delta: f32, out: &mut Vec<(Column, f32)>) {
    out.clear();
    out.extend_from_slice(start);
    let Some(i) = out.iter().position(|e| e.0 == c) else {
        return;
    };
    let w0 = start[i].1;
    if i + 1 == out.len() {
        out[i].1 = (w0 + delta).max(m::COLUMN_MIN_WIDTH.min(w0));
        return;
    }
    if delta <= 0.0 {
        let shrink = (-delta).min((w0 - m::COLUMN_MIN_WIDTH).max(0.0));
        out[i].1 = w0 - shrink;
        out[i + 1].1 += shrink;
        return;
    }
    let mut wanted = delta;
    let mut gained = 0.0;
    for e in &mut out[i + 1..] {
        if wanted <= 0.0 {
            break;
        }
        let take = (e.1 - m::COLUMN_MIN_WIDTH).clamp(0.0, wanted);
        e.1 -= take;
        wanted -= take;
        gained += take;
    }
    out[i].1 = w0 + gained;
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
fn fit(h: &mut HeaderState) {
    let fixed = h.resize.map(|r| r.0);
    let name = h.cols.iter().position(|e| e.0 == Column::Name);
    let others: f32 = h.cols.iter().filter(|e| e.0 != Column::Name).map(|e| e.2).sum();
    let floor = if name.is_some() { comfortable_width(Column::Name) } else { 0.0 };
    let mut over = others + floor - h.avail;
    let stages: [fn(Column) -> f32; 2] = [comfortable_width, |_| m::COLUMN_MIN_WIDTH];
    for floor in stages {
        if over <= 0.0 {
            break;
        }
        let spare = |&(c, _, w): &(Column, f32, f32)| match c {
            Column::Name => 0.0,
            _ if Some(c) == fixed => 0.0,
            _ => (w - floor(c)).max(0.0),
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
    if let Some(i) = name {
        let others: f32 = h.cols.iter().filter(|e| e.0 != Column::Name).map(|e| e.2).sum();
        h.cols[i].2 = (h.avail - others).max(m::COLUMN_MIN_WIDTH);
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
        Column::Dimensions => 110.0,
        Column::Duration => 80.0,
        Column::Compare => 120.0,
        Column::Tags => 140.0,
        Column::Hash => 150.0,
        Column::Checksum => 300.0,
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, HeaderState, comfortable_width, fit, resize};
    use crate::theme::metrics::COLUMN_MIN_WIDTH;

    fn header(widths: &[(Column, f32)], avail: f32) -> HeaderState {
        let cols = widths.iter().map(|&(c, w)| (c, 0.0, w)).collect();
        HeaderState { cols, avail, ..Default::default() }
    }

    const START: [(Column, f32); 3] = [(Column::Name, 300.0), (Column::Modified, 150.0), (Column::Size, 100.0)];

    fn widths(c: Column, delta: f32) -> Vec<f32> {
        let mut out = Vec::new();
        resize(&START, c, delta, &mut out);
        out.iter().map(|e| e.1).collect()
    }

    #[test]
    fn the_name_fills_the_width_the_others_leave() {
        let mut h = header(&[(Column::Name, 0.0), (Column::Modified, 150.0), (Column::Size, 100.0)], 800.0);
        fit(&mut h);
        assert_eq!(h.cols[0].2, 550.0);
        assert_eq!((h.cols[1].1, h.cols[2].1), (550.0, 700.0));
        assert_eq!(h.total_width(), 800.0);
    }

    #[test]
    fn a_name_in_the_middle_fills_too() {
        let mut h = header(&[(Column::Size, 100.0), (Column::Name, 0.0), (Column::Type, 100.0)], 600.0);
        fit(&mut h);
        assert_eq!(h.cols[1].2, 400.0);
        assert_eq!(h.cols[2].1, 500.0);
    }

    #[test]
    fn wide_columns_shrink_so_the_name_keeps_its_comfortable_width() {
        let mut h = header(
            &[(Column::Name, 0.0), (Column::Modified, 390.0), (Column::Size, 100.0), (Column::Status, 44.0)],
            600.0,
        );
        fit(&mut h);
        assert!((h.total_width() - 600.0).abs() < 0.01, "{}", h.total_width());
        assert_eq!(h.cols[3].2, 44.0, "Status is already at its comfortable width");
        assert!((h.cols[0].2 - comfortable_width(Column::Name)).abs() < 0.01);
    }

    #[test]
    fn a_too_narrow_list_shrinks_everything_to_the_smallest_width_and_scrolls() {
        let mut h = header(&[(Column::Name, 0.0), (Column::Modified, 150.0), (Column::Size, 100.0)], 50.0);
        fit(&mut h);
        assert!(h.cols.iter().all(|e| (e.2 - COLUMN_MIN_WIDTH).abs() < 0.01));
    }

    #[test]
    fn a_border_moved_right_takes_room_from_the_nearest_right_neighbor() {
        assert_eq!(widths(Column::Name, 100.0), [400.0, 50.0, 100.0]);
    }

    #[test]
    fn a_border_moved_right_goes_on_to_the_next_neighbors_down_to_their_smallest_width() {
        assert_eq!(widths(Column::Name, 1000.0), [300.0 + 110.0 + 60.0, COLUMN_MIN_WIDTH, COLUMN_MIN_WIDTH]);
    }

    #[test]
    fn a_border_moved_left_gives_the_room_to_the_right_neighbor() {
        assert_eq!(widths(Column::Modified, -50.0), [300.0, 100.0, 150.0]);
    }

    #[test]
    fn a_border_moved_left_stops_at_the_smallest_width() {
        assert_eq!(widths(Column::Modified, -500.0), [300.0, COLUMN_MIN_WIDTH, 210.0]);
    }

    #[test]
    fn the_last_border_changes_the_last_column_alone() {
        assert_eq!(widths(Column::Size, 40.0), [300.0, 150.0, 140.0]);
        assert_eq!(widths(Column::Size, -500.0), [300.0, 150.0, COLUMN_MIN_WIDTH]);
    }
}
