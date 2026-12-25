//! Lines of pictures that keep their own shapes ([`PictureLines`]): in a line all are equally high and as wide as
//! their [`Aspect`] asks, and the height is chosen so that the line fills the list's width; only the last line of a
//! group may end earlier. Where a line breaks depends on every shape before it, so unlike the other layouts this one
//! is built once for its rows and kept: a line's place and each row's left edge.

use super::GROUP_HEAD;
use super::groups::{GroupIx, GroupStarts, Toward};
use filemar_fs::listing::{Row, Rows};
use filemar_ui_base::geom::{Rect, V2, v2};
use std::sync::Arc;

/// How many times as wide as high a picture's tile is, within what a line can show: a banner or a long screenshot
/// is cropped to the nearest shape in this range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aspect(f32);

impl Aspect {
    const NARROWEST: f32 = 0.4;
    const WIDEST: f32 = 4.0;
    pub const SQUARE: Aspect = Aspect(1.0);
    /// What most cameras take, lying: for a picture whose size is not known.
    pub const PHOTO: Aspect = Aspect(1.5);

    /// The shape of a picture of `width` × `height` pixels; `None` for one without an area.
    pub fn of(width: u32, height: u32) -> Option<Aspect> {
        (width > 0 && height > 0).then(|| Aspect((width as f32 / height as f32).clamp(Self::NARROWEST, Self::WIDEST)))
    }
}

/// One line: its rows start at `first` and end where the next line's start.
#[derive(Clone, Copy, Debug)]
struct Line {
    first: Row,
    top: f32,
    height: f32,
}

#[derive(Debug)]
struct Built {
    width: f32,
    /// The height the lines are chosen near to.
    wanted: f32,
    groups: GroupStarts,
    /// The top of each group's head.
    heads: Vec<f32>,
    lines: Vec<Line>,
    /// The left edge of each row.
    lefts: Vec<f32>,
    /// The width of each row as a multiple of its line's height.
    aspects: Vec<Aspect>,
    bottom: f32,
}

/// The lines of an order of pictures; cheap to copy.
#[derive(Clone, Debug)]
pub struct PictureLines(Arc<Built>);

impl PictureLines {
    /// The lines of rows of the shapes `aspects`, each about `wanted` high, in a list `width` wide; each group
    /// starts a new line below its head.
    pub fn new(aspects: Vec<Aspect>, width: f32, wanted: f32, groups: GroupStarts) -> PictureLines {
        let (width, wanted, n) = (width.max(1.0), wanted.max(1.0), aspects.len());
        let mut built = Built {
            width,
            wanted,
            heads: Vec::with_capacity(groups.len()),
            lines: Vec::new(),
            lefts: Vec::with_capacity(n),
            aspects,
            bottom: 0.0,
            groups,
        };
        if built.groups.is_empty() {
            built.block(Rows::all(n));
        }
        for g in 0..built.groups.len() {
            built.heads.push(built.bottom);
            built.bottom += GROUP_HEAD;
            built.block(built.groups.rows(GroupIx::new(g), n));
        }
        PictureLines(Arc::new(built))
    }

    pub(super) fn groups(&self) -> &GroupStarts {
        &self.0.groups
    }

    pub(super) fn bottom(&self) -> f32 {
        self.0.bottom
    }

    /// How far one line is from the next, about.
    pub(super) fn pitch(&self) -> f32 {
        self.0.wanted
    }

    pub(super) fn head(&self, g: GroupIx) -> Rect {
        Rect::from_min_size(v2(0.0, self.0.heads[g.as_usize()]), v2(self.0.width, GROUP_HEAD))
    }

    /// The last group whose head starts at or above height `y` (the first for a height above them all); `None`: not
    /// grouped.
    pub(super) fn group_at(&self, y: f32) -> Option<GroupIx> {
        let heads = &self.0.heads;
        (!heads.is_empty()).then(|| GroupIx::new(heads.partition_point(|&top| top <= y).saturating_sub(1)))
    }

    /// The tile of `row`; an empty one at the end for a row the lines were not built for (yet).
    pub(super) fn rect(&self, row: Row) -> Rect {
        let built = &*self.0;
        let at = row.as_usize();
        let (Some(line), Some(&left), Some(aspect)) = (self.line_of(row), built.lefts.get(at), built.aspects.get(at))
        else {
            return Rect::from_min_size(v2(0.0, built.bottom), V2::ZERO);
        };
        let line = built.lines[line];
        Rect::from_min_size(v2(left, line.top), v2(aspect.0 * line.height, line.height))
    }

    /// The rows of the lines that reach into the heights from `top` to `bottom`.
    pub(super) fn between(&self, top: f32, bottom: f32) -> Rows {
        let lines = &self.0.lines;
        let first = lines.partition_point(|line| line.top + line.height < top);
        let end = lines.partition_point(|line| line.top <= bottom);
        Rows::new(self.first_of(first), self.first_of(end.max(first)))
    }

    /// The row at `p`; one near it where `p` is on none.
    pub(super) fn near(&self, p: V2) -> Option<Row> {
        let line = self.0.lines.partition_point(|line| line.top <= p.y).checked_sub(1)?;
        let rows = self.line_rows(line);
        let lefts = &self.0.lefts[rows.start().as_usize()..rows.end().as_usize()];
        Some(rows.start().forward(lefts.partition_point(|&left| left <= p.x).saturating_sub(1)))
    }

    /// How many rows about fill a viewport `height` high.
    pub(super) fn page(&self, height: f32) -> usize {
        let per_line = (self.0.lefts.len() / self.0.lines.len().max(1)).max(1);
        ((height / self.0.wanted).floor() as usize).max(1) * per_line
    }

    /// The row in the next line that way whose middle is nearest to that of `row`; `None` when there is no line.
    pub(super) fn across(&self, row: Row, toward: Toward) -> Option<Row> {
        let line = self.line_of(row)?;
        let next = match toward {
            Toward::Back => line.checked_sub(1)?,
            Toward::Forward => line + 1,
        };
        let middle = self.rect(row).center().x;
        let away = |row: &Row| (self.rect(*row).center().x - middle).abs();
        (next < self.0.lines.len()).then(|| self.line_rows(next).min_by(|a, b| away(a).total_cmp(&away(b)))).flatten()
    }

    fn line_of(&self, row: Row) -> Option<usize> {
        self.0.lines.partition_point(|line| line.first <= row).checked_sub(1)
    }

    /// The first row of line `line`, for the one past the last line the end of all rows.
    fn first_of(&self, line: usize) -> Row {
        self.0.lines.get(line).map_or(Row::new(self.0.lefts.len()), |line| line.first)
    }

    fn line_rows(&self, line: usize) -> Rows {
        Rows::new(self.first_of(line), self.first_of(line + 1))
    }
}

impl Built {
    /// Breaks `rows` into lines below what is there.
    fn block(&mut self, rows: Rows) {
        let mut first = rows.start();
        // The width of the line so far, as a multiple of its height.
        let mut across = 0.0;
        for row in rows {
            let with = across + self.aspects[row.as_usize()].0;
            if with * self.wanted < self.width {
                across = with;
                continue;
            }
            // The line is full: it ends before or after this row, whichever brings its height nearer to the wanted.
            let off = |across: f32| (self.width / across - self.wanted).abs();
            if across > 0.0 && off(across) < off(with) {
                self.line(Rows::new(first, row), self.width / across);
                (first, across) = (row, with - across);
                if across * self.wanted < self.width {
                    continue;
                }
            } else {
                across = with;
            }
            self.line(Rows::new(first, row.forward(1)), self.width / across);
            (first, across) = (row.forward(1), 0.0);
        }
        if first < rows.end() {
            self.line(Rows::new(first, rows.end()), self.wanted);
        }
    }

    fn line(&mut self, rows: Rows, height: f32) {
        self.lines.push(Line { first: rows.start(), top: self.bottom, height });
        let mut left = 0.0;
        for row in rows {
            self.lefts.push(left);
            left += self.aspects[row.as_usize()].0 * height;
        }
        self.bottom += height;
    }
}
