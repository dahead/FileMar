//! A panel over a drawn world (a finder list, the carried files with their buttons, a map): its frame, the look of
//! its list, and what a click in it hits ([`PanelHit`]).

use super::plate::{self, Plate};
use crate::view_parts::{FinderRow, FinderStyle};
use filemar_fs::path::ItemLocation;
use filemar_fs::transfer::TransferMode;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::mix;
use gpui::Rgba;

/// The height of a panel's row, the rows a list shows at once, and a panel's width.
pub const ROW: f32 = 26.0;
pub const ROWS: usize = 12;
pub const WIDTH: f32 = 520.0;

/// The look of a panel's finder list.
pub const LIST_STYLE: FinderStyle =
    FinderStyle { row: ROW, rows: ROWS, max: 500, radius: plate::RADIUS, solid: Plate::HIGH_CONTRAST.fill };

/// What a click in an open panel hits; `X` is what only one view's panels hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PanelHit<X> {
    /// A row of the finder list.
    Row(usize),
    /// The button that drops the carried files here.
    Drop(TransferMode),
    /// The button that stops carrying the files.
    LetGo,
    Own(X),
}

/// The clickable parts of the open panel as last painted, and its frame (a click inside it keeps it open).
pub struct PanelHits<X> {
    frame: Rect,
    hits: Vec<(Rect, PanelHit<X>)>,
}

impl<X> Default for PanelHits<X> {
    fn default() -> Self {
        Self { frame: Rect::default(), hits: Vec::new() }
    }
}

impl<X: Copy> PanelHits<X> {
    /// Paints the panel's frame in the middle of `area` over the shaded world (`shade`), `width` wide at most and
    /// `rows` rows high below `title`, in the colors of `look`; returns the frame.
    pub fn paint_frame(
        &mut self,
        pt: &mut Painter,
        area: Rect,
        (rows, width): (usize, f32),
        title: &str,
        (look, shade): (Plate, Rgba),
    ) -> Rect {
        pt.rect(area, 0.0, shade);
        let h = ((rows as f32 + 2.0) * ROW + 2.0 * plate::PAD).min(area.height() - 16.0);
        let w = width.min(area.width() - 32.0);
        let r = Rect::from_center_size(area.center(), v2(w, h));
        pt.rect(r, plate::RADIUS * 2.0, look.fill);
        self.frame = r;
        pt.text(v2(r.left() + 12.0, r.top() + ROW * 0.6), Align::Left, title, Size::Map, look.text);
        r
    }

    /// How many rows the panel of `count` carried files shows.
    pub fn carried_rows(count: usize) -> usize {
        count.clamp(1, ROWS - 2)
    }

    /// Paints the carried `files` into the frame `r` (`empty` when there are none) in the colors of `look`, and
    /// below them `buttons` with their labels, mixed from `accent`; the buttons are the frame's clickable parts.
    pub fn paint_carried(
        &mut self,
        pt: &mut Painter,
        r: Rect,
        (files, empty): (&[ItemLocation], &str),
        (look, accent): (Plate, Rgba),
        buttons: &[(String, PanelHit<X>)],
    ) {
        let shown = Self::carried_rows(files.len());
        let mut y = r.top() + ROW * 1.6;
        if files.is_empty() {
            pt.text(v2(r.center().x, y), Align::Center, empty, Size::Body, look.dim);
        }
        for file in files.iter().take(shown) {
            let (line, _) = pt.name_line_in(&file.to_string(), Size::Body, look.text, r.width() - 24.0);
            pt.line(&line, r.left() + 12.0, y, Size::Body);
            y += ROW;
        }
        if files.len() > shown {
            let more = format!("+{}", files.len() - shown);
            pt.text(v2(r.left() + 12.0, y), Align::Left, &more, Size::Small, look.dim);
        }
        self.hits.clear();
        if files.is_empty() || buttons.is_empty() {
            return;
        }
        const GAP: f32 = 8.0;
        let width = (r.width() - 24.0 - (buttons.len() - 1) as f32 * GAP) / buttons.len() as f32;
        let top = r.bottom() - ROW - 12.0;
        for (k, (label, hit)) in buttons.iter().enumerate() {
            let b = Rect::from_min_size(v2(r.left() + 12.0 + k as f32 * (width + GAP), top), v2(width, 24.0));
            pt.rect(b, plate::RADIUS, mix(accent, Plate::HIGH_CONTRAST.fill, 0.35));
            pt.text(b.center(), Align::Center, label, Size::Small, Plate::HIGH_CONTRAST.text);
            self.hits.push((b, *hit));
        }
    }

    /// Whether `p` is inside the panel's frame.
    pub fn in_frame(&self, p: V2) -> bool {
        self.frame.contains(p)
    }

    /// The clickable parts of this frame.
    pub fn set(&mut self, hits: Vec<(Rect, PanelHit<X>)>) {
        self.hits = hits;
    }

    /// The rows of a finder list as the clickable parts of this frame.
    pub fn set_rows(&mut self, rows: Vec<FinderRow>) {
        self.hits = rows.into_iter().map(|FinderRow { rect, row }| (rect, PanelHit::Row(row))).collect();
    }

    /// What lies at `p`.
    pub fn hit(&self, p: V2) -> Option<PanelHit<X>> {
        self.hits.iter().find(|(r, _)| r.contains(p)).map(|&(_, hit)| hit)
    }
}
