//! Widths of the details view's columns: laying them out from the settings, fitting them into the list's width,
//! and resizing one column by dragging its right border.

use super::HeaderState;
use crate::list::Scope;
use crate::theme::metrics as m;
use filemar_core::settings::{Column, Settings};

/// What decides which columns are shown besides the settings.
pub(crate) struct Shown {
    pub cloud: bool,
    pub search: Option<Scope>,
    pub trash: bool,
}

/// Lays out the visible columns into `avail` points (the status column only in cloud folders; search
/// results get "Folder" and, for a full-text search, "Match" right after the name; the trash
/// gets the original location). While a border is dragged the list shows the dragged widths.
pub(crate) fn arrange(h: &mut HeaderState, settings: &Settings, shown: Shown, avail: f32) {
    let Shown { cloud, search, trash } = shown;
    h.cols.clear();
    h.trash = trash;
    h.avail = avail;
    let mut x = 0.0;
    let mut push = |c: Column, h: &mut HeaderState| {
        let live = h.live.iter().find(|e| e.0 == c).map(|e| e.1);
        let saved = || settings.column_widths.get(c.id()).copied();
        let w = live.or_else(saved).unwrap_or_else(|| default_width(c));
        h.cols.push((c, x, w));
        x += w;
    };
    for &c in &settings.columns {
        match c {
            Column::Status if !cloud => continue,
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

/// The shown widths after the right border of column `c` moved by `delta` points from where it was pressed
/// (`start`: the shown widths at the press). A wider column first takes the free room right of the last column,
/// then room from the columns to its right, nearest first, down to their smallest width – the columns left of it
/// never move. A narrower column stops at the smallest width; the room it gives up stays free.
pub(super) fn resize(start: &[(Column, f32)], c: Column, delta: f32, avail: f32, out: &mut Vec<(Column, f32)>) {
    out.clear();
    out.extend_from_slice(start);
    let Some(i) = out.iter().position(|e| e.0 == c) else {
        return;
    };
    let w0 = start[i].1;
    if delta <= 0.0 {
        out[i].1 = (w0 + delta).max(m::COLUMN_MIN_WIDTH.min(w0));
        return;
    }
    let total: f32 = start.iter().map(|e| e.1).sum();
    let mut gained = delta.min((avail - total).max(0.0));
    let mut wanted = delta - gained;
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
    }
}

/// Shrinks the shown columns until they fit the width, so none lies hidden past the right edge (a narrower window):
/// first the name down to its comfortable width, then every column towards its comfortable width, then towards the
/// smallest one (only a window narrower than that scrolls). The column being resized keeps the pointer's width. The
/// saved widths stay as they are: a wider window shows them again.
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
        Column::Dimensions => 110.0,
        Column::Duration => 80.0,
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, HeaderState, comfortable_width, fit, resize};
    use crate::theme::metrics::COLUMN_MIN_WIDTH;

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

    const START: [(Column, f32); 3] = [(Column::Name, 300.0), (Column::Modified, 150.0), (Column::Size, 100.0)];

    fn widths(c: Column, delta: f32, avail: f32) -> Vec<f32> {
        let mut out = Vec::new();
        resize(&START, c, delta, avail, &mut out);
        out.iter().map(|e| e.1).collect()
    }

    #[test]
    fn wide_columns_shrink_until_the_last_one_is_visible() {
        let mut h = header(&[(Column::Name, 750.0), (Column::Modified, 390.0), (Column::Size, 100.0)], 600.0);
        h.cols.push((Column::Status, 1240.0, 44.0));
        fit(&mut h);
        assert!((h.total_width() - 600.0).abs() < 0.01, "{}", h.total_width());
        assert_eq!(h.cols[3].2, 44.0, "Status is already at its comfortable width");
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

    #[test]
    fn a_wider_column_takes_the_free_room_first() {
        assert_eq!(widths(Column::Name, 30.0, 600.0), [330.0, 150.0, 100.0]);
    }

    #[test]
    fn a_wider_column_then_takes_room_from_its_nearest_right_neighbor() {
        assert_eq!(widths(Column::Name, 150.0, 600.0), [450.0, 50.0, 100.0]);
    }

    #[test]
    fn a_wider_column_stops_when_the_columns_right_of_it_are_at_their_smallest() {
        let w = widths(Column::Name, 1000.0, 600.0);
        assert_eq!(w, [600.0 - 2.0 * COLUMN_MIN_WIDTH, COLUMN_MIN_WIDTH, COLUMN_MIN_WIDTH]);
    }

    #[test]
    fn columns_left_of_the_resized_one_keep_their_width() {
        assert_eq!(widths(Column::Modified, 200.0, 550.0), [300.0, 210.0, COLUMN_MIN_WIDTH]);
    }

    #[test]
    fn the_last_column_grows_only_into_free_room() {
        assert_eq!(widths(Column::Size, 200.0, 600.0), [300.0, 150.0, 150.0]);
    }

    #[test]
    fn a_narrower_column_stops_at_its_smallest_width_and_leaves_the_others() {
        assert_eq!(widths(Column::Modified, -500.0, 550.0), [300.0, COLUMN_MIN_WIDTH, 100.0]);
    }
}
