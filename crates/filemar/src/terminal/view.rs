//! Drawing a terminal: backgrounds, selection, text and cursor on a grid of monospace cells.
//!
//! Each visible row keeps its laid-out text (galleys) and background runs, keyed by the row's stamp: rows that did
//! not change since the last frame cost no layout and no allocation. Text runs break at style changes and at
//! characters that may come from a fallback font (other widths), which are placed at their own cell instead.

use super::TermSession;
use super::colors::Colors;
use crate::theme::metrics as m;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, FontId, Galley, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use filemar_core::terminal::{CursorShape, Row, attrs};
use std::sync::Arc;

/// A selected range: the unit under the anchor (cell, word or line) and the unit under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: ((u64, usize), (u64, usize)),
    pub head: ((u64, usize), (u64, usize)),
}

impl Selection {
    /// First and last selected cell (absolute line, column).
    pub fn range(&self) -> ((u64, usize), (u64, usize)) {
        (self.anchor.0.min(self.head.0), self.anchor.1.max(self.head.1))
    }
}

#[derive(Default)]
struct RowCache {
    stamp: u64,
    /// Background runs that differ from the default background: first column, end column, color.
    bgs: Vec<(usize, usize, Color32)>,
    /// Text runs: first column, laid out text, bold (drawn a second time one pixel to the right).
    texts: Vec<(usize, Arc<Galley>, bool)>,
}

#[derive(Default)]
pub struct ViewState {
    /// Lines scrolled back into the history (0 = following the output).
    pub scroll: usize,
    pub selection: Option<Selection>,
    /// How the selection grows while dragging: 1 = cells, 2 = words, 3 = lines.
    pub select_by: u8,
    rows: Vec<RowCache>,
    cache_key: (usize, u32, u32),
    /// Top-left of the grid and the size of one cell (set when drawing; used for hit-testing).
    pub origin: Pos2,
    pub cell: Vec2,
    /// Grid size last sent to the shell.
    pub size: Option<filemar_platform::pty::PtySize>,
    /// Fractional wheel lines not applied yet.
    pub wheel: f32,
    /// Button held for mouse reporting, and the cell last reported.
    pub mouse_down: Option<filemar_core::terminal::input::MouseButton>,
    pub last_cell: (usize, usize),
    /// Last primary press: time, cell and click count (for double and triple clicks).
    pub last_press: (f64, (usize, usize), u8),
    /// Unit under the press that started a selection drag.
    pub drag_anchor: Option<((u64, usize), (u64, usize))>,
}

/// The terminal font and the size of one cell (height snapped to whole pixels so rows do not blur).
pub fn metrics(ctx: &egui::Context) -> (FontId, Vec2) {
    let font = FontId::monospace(m::TERMINAL_FONT);
    let (w, h) = ctx.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    let ppp = ctx.pixels_per_point();
    (font, vec2(w, (h * ppp).ceil() / ppp))
}

/// Columns and rows that fit into `rect`.
pub fn grid_size(rect: Rect, cell: Vec2) -> (u16, u16) {
    let inner = rect.shrink(m::TERMINAL_PAD);
    let cols = (inner.width() / cell.x).floor().clamp(2.0, 1000.0) as u16;
    let rows = (inner.height() / cell.y).floor().clamp(1.0, 500.0) as u16;
    (cols, rows)
}

impl ViewState {
    /// The cell under `pos` (clamped to the grid): visible row and column.
    pub fn cell_at(&self, pos: Pos2, cols: usize, lines: usize) -> (usize, usize) {
        let rel = pos - self.origin;
        let col = (rel.x / self.cell.x).floor().clamp(0.0, cols as f32 - 1.0) as usize;
        let row = (rel.y / self.cell.y).floor().clamp(0.0, lines as f32 - 1.0) as usize;
        (row, col)
    }
}

pub fn paint(painter: &Painter, rect: Rect, s: &mut TermSession, colors: &Colors, focused: bool) {
    let ctx = painter.ctx().clone();
    let (font, cell) = metrics(&ctx);
    let ppp = ctx.pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let mut t = super::io::lock(&s.term);
    let view = &mut s.view;
    painter.rect_filled(rect, 0.0, colors.bg);
    let origin = pos2(snap(rect.left() + m::TERMINAL_PAD), snap(rect.top() + m::TERMINAL_PAD));
    view.origin = origin;
    view.cell = cell;
    let (cols, lines) = (t.cols(), t.lines());
    view.scroll = view.scroll.min(t.history_len());
    t.stamp_rows(view.scroll);
    let key = (colors.key, font.size.to_bits(), ppp.to_bits());
    if view.cache_key != key {
        view.rows.clear();
        view.cache_key = key;
    }
    view.rows.resize_with(lines, RowCache::default);
    let x_of = |col: usize| snap(origin.x + col as f32 * cell.x);
    let selection = view.selection.map(|s| s.range());
    for i in 0..lines {
        let row = t.view_row(view.scroll, i);
        let cache = &mut view.rows[i];
        if cache.stamp != row.stamp {
            build_row(painter, row, colors, &font, cache);
            cache.stamp = row.stamp;
        }
        let y = origin.y + i as f32 * cell.y;
        let band = |c0: usize, c1: usize| Rect::from_min_max(pos2(x_of(c0), y), pos2(x_of(c1), y + cell.y));
        for &(c0, c1, color) in &cache.bgs {
            painter.rect_filled(band(c0, c1), 0.0, color);
        }
        if let Some((a, b)) = selection {
            let line = t.view_line(view.scroll, i);
            if (a.0..=b.0).contains(&line) {
                let c0 = if line == a.0 { a.1 } else { 0 };
                let c1 = if line == b.0 { (b.1 + 1).min(cols) } else { cols };
                painter.rect_filled(band(c0, c1), 0.0, colors.selection);
            }
        }
        for (col, galley, bold) in &cache.texts {
            let at = pos2(x_of(*col), y);
            painter.galley(at, galley.clone(), colors.fg);
            if *bold {
                // The monospace font has no bold face: the run is drawn again one physical pixel to the right.
                painter.galley(at + vec2(1.0 / ppp, 0.0), galley.clone(), colors.fg);
            }
        }
    }
    if view.scroll == 0 && t.modes().cursor_visible {
        let (row, col, shape) = t.cursor();
        let here = t.view_row(0, row).cells[col];
        let width = if here.attrs & attrs::WIDE != 0 { 2.0 } else { 1.0 };
        let r = Rect::from_min_size(pos2(x_of(col), origin.y + row as f32 * cell.y), vec2(cell.x * width, cell.y));
        let thin = 2.0f32.max(1.0 / ppp);
        match (focused, shape) {
            (false, _) => {
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, colors.cursor), StrokeKind::Inside);
            }
            (true, CursorShape::Block) => {
                painter.rect_filled(r, 0.0, colors.cursor);
                if here.ch != ' ' {
                    let (_, bg) = colors.resolve(&here);
                    painter.text(r.min, Align2::LEFT_TOP, here.ch, font.clone(), bg);
                }
            }
            (true, CursorShape::Underline) => {
                painter.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - thin), r.max), 0.0, colors.cursor);
            }
            (true, CursorShape::Bar) => {
                painter.rect_filled(Rect::from_min_size(r.min, vec2(thin, r.height())), 0.0, colors.cursor);
            }
        }
    }
}

/// Characters the monospace font draws one cell wide: a run of them keeps the grid.
fn grid_safe(c: char) -> bool {
    c.is_ascii() || ('\u{a0}'..='\u{17f}').contains(&c) || ('\u{2500}'..='\u{259f}').contains(&c)
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    fg: Color32,
    bold: bool,
    underline: bool,
    strike: bool,
    italic: bool,
}

fn build_row(painter: &Painter, row: &Row, colors: &Colors, font: &FontId, cache: &mut RowCache) {
    cache.bgs.clear();
    cache.texts.clear();
    let mut run = String::new();
    let (mut run_col, mut run_style) = (0, None);
    let cells = &row.cells;
    let mut col = 0;
    while col < cells.len() {
        let cell = &cells[col];
        if cell.attrs & attrs::SPACER != 0 {
            col += 1;
            continue;
        }
        let width = if cell.attrs & attrs::WIDE != 0 { 2 } else { 1 };
        let (fg, bg) = colors.resolve(cell);
        if bg != colors.bg {
            match cache.bgs.last_mut() {
                Some(last) if last.1 == col && last.2 == bg => last.1 = col + width,
                _ => cache.bgs.push((col, col + width, bg)),
            }
        }
        let style = Style {
            fg,
            bold: cell.attrs & attrs::BOLD != 0,
            underline: cell.attrs & attrs::UNDERLINE != 0,
            strike: cell.attrs & attrs::STRIKE != 0,
            italic: cell.attrs & attrs::ITALIC != 0,
        };
        let safe = width == 1 && grid_safe(cell.ch);
        if !safe || run_style != Some(style) {
            flush(painter, font, &mut run, run_col, run_style, cache);
            run_col = col;
            run_style = Some(style);
        }
        run.push(cell.ch);
        if !safe {
            flush(painter, font, &mut run, run_col, run_style.take(), cache);
        }
        col += width;
    }
    flush(painter, font, &mut run, run_col, run_style, cache);
}

fn flush(painter: &Painter, font: &FontId, run: &mut String, col: usize, style: Option<Style>, cache: &mut RowCache) {
    let Some(style) = style else {
        run.clear();
        return;
    };
    let lines = style.underline || style.strike;
    let text = if lines { run.as_str() } else { run.trim_end() };
    if text.trim_start().is_empty() && !lines {
        run.clear();
        return;
    }
    let line = |on: bool| if on { Stroke::new(1.0, style.fg) } else { Stroke::NONE };
    let format = TextFormat {
        font_id: font.clone(),
        color: style.fg,
        italics: style.italic,
        underline: line(style.underline),
        strikethrough: line(style.strike),
        ..Default::default()
    };
    let job = LayoutJob::single_section(text.to_owned(), format);
    cache.texts.push((col, painter.layout_job(job), style.bold));
    run.clear();
}
