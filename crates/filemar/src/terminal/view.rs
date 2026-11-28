//! Painting a terminal: backgrounds, selection, text and cursor on a grid of monospace cells, as a custom GPUI
//! element.
//!
//! Each visible row keeps its shaped text runs and background runs, keyed by the row's stamp: rows that did not
//! change since the last frame cost no shaping and no allocation. Text runs break at style changes and at characters
//! that may come from a fallback font (other widths), which are placed at their own cell instead.

use super::TermSession;
use super::colors::Colors;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mono::mono_font};
use filemar_platform::pty::PtySize;
use filemar_term::{Cell, CursorShape, Row};
use gpui::{
    App, Bounds, Element, ElementId, ElementInputHandler, Entity, Font, FontStyle, FontWeight, GlobalElementId,
    IntoElement, LayoutId, Pixels, Point, Rgba, ShapedLine, SharedString, Size, StrikethroughStyle, Style, TextAlign,
    TextRun, UnderlineStyle, Window, fill, outline, point, px, relative, size,
};

/// A selected range: the unit under the anchor (cell, word or line) and the unit under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) anchor: ((u64, usize), (u64, usize)),
    pub(crate) head: ((u64, usize), (u64, usize)),
}

impl Selection {
    /// First and last selected cell (absolute line, column).
    pub(crate) fn range(&self) -> ((u64, usize), (u64, usize)) {
        (self.anchor.0.min(self.head.0), self.anchor.1.max(self.head.1))
    }
}

#[derive(Default)]
pub(crate) struct RowCache {
    stamp: u64,
    /// Background runs that differ from the default background: first column, end column, color.
    bgs: Vec<(usize, usize, Rgba)>,
    /// Text runs: first column and the shaped text.
    texts: Vec<(usize, ShapedLine)>,
}

#[derive(Default)]
pub(crate) struct ViewState {
    /// Lines scrolled back into the history (0 = following the output).
    pub(crate) scroll: usize,
    pub(crate) selection: Option<Selection>,
    /// How the selection grows while dragging: 1 = cells, 2 = words, 3 = lines.
    pub(crate) select_by: u8,
    rows: Vec<RowCache>,
    cache_key: (usize, u32, u32),
    /// Top-left of the grid and the size of one cell (set when laying out; used for hit-testing).
    pub(crate) origin: Point<Pixels>,
    pub(crate) cell: Size<Pixels>,
    /// Grid size last sent to the shell.
    pub(crate) size: Option<PtySize>,
    /// Fractional wheel lines not applied yet.
    pub(crate) wheel: f32,
    /// Button held for mouse reporting, and the cell last reported.
    pub(crate) mouse_down: Option<filemar_term::MouseButton>,
    pub(crate) last_cell: (usize, usize),
    /// Unit under the press that started a selection drag.
    pub(crate) drag_anchor: Option<((u64, usize), (u64, usize))>,
}

impl ViewState {
    /// The cell under `pos` (clamped to the grid): visible row and column.
    pub(crate) fn cell_at(&self, pos: Point<Pixels>, cols: usize, lines: usize) -> (usize, usize) {
        let rel = pos - self.origin;
        let w = f32::from(self.cell.width).max(1.0);
        let h = f32::from(self.cell.height).max(1.0);
        let col = (f32::from(rel.x) / w).floor().clamp(0.0, cols as f32 - 1.0) as usize;
        let row = (f32::from(rel.y) / h).floor().clamp(0.0, lines as f32 - 1.0) as usize;
        (row, col)
    }
}

/// The terminal font and the size of one cell (height snapped to whole device pixels so rows do not blur).
pub(crate) fn metrics(window: &Window) -> (Font, Size<Pixels>) {
    let font = mono_font(window);
    let ts = window.text_system();
    let id = ts.resolve_font(&font);
    let w = ts.advance(id, px(m::TERMINAL_FONT), 'M').map_or(px(m::TERMINAL_FONT * 0.6), |s| s.width);
    let scale = window.scale_factor();
    let h = (m::TERMINAL_FONT * 1.2 * scale).ceil() / scale;
    (font, size(w, px(h)))
}

/// Columns and rows that fit into `bounds`.
pub(crate) fn grid_size(bounds: Bounds<Pixels>, cell: Size<Pixels>) -> (u16, u16) {
    let w = f32::from(bounds.size.width) - 2.0 * m::TERMINAL_PAD;
    let h = f32::from(bounds.size.height) - 2.0 * m::TERMINAL_PAD;
    let cols = (w / f32::from(cell.width)).floor().clamp(2.0, 1000.0) as u16;
    let rows = (h / f32::from(cell.height)).floor().clamp(1.0, 500.0) as u16;
    (cols, rows)
}

/// The grid of one session.
pub(crate) struct TerminalElement {
    pub(crate) session: Entity<TermSession>,
    pub(crate) palette: &'static Palette,
    pub(crate) focused: bool,
}

impl IntoElement for TerminalElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

/// What prepaint hands to paint: the row caches (taken from the session and put back after painting), the
/// selected columns per row and the cursor.
pub(crate) struct Frame {
    rows: Vec<RowCache>,
    selected: Vec<Option<(usize, usize)>>,
    cursor: Option<(usize, usize, f32, CursorShape, Option<ShapedLine>)>,
    marked: Option<ShapedLine>,
    origin: Point<Pixels>,
    cell: Size<Pixels>,
    cols: usize,
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let (font, cell) = metrics(window);
        let (cols, rows) = grid_size(bounds, cell);
        let shared = Shared::get(cx);
        // Only a session that has not started yet needs the shells.
        let shells = if self.session.read(cx).started() { None } else { shared.shell_list() };
        let colors = Colors::new(self.palette);
        let focused = self.focused;
        self.session.update(cx, |s, _| {
            let size = PtySize { cols, rows };
            if s.view.size != Some(size) {
                if s.started() {
                    s.resize(size);
                }
                s.view.size = Some(size);
            }
            s.ensure_started(shells.as_deref(), size);
            let scale = window.scale_factor();
            let snap = |v: Pixels| px((f32::from(v) * scale).round() / scale);
            let origin =
                point(snap(bounds.origin.x + px(m::TERMINAL_PAD)), snap(bounds.origin.y + px(m::TERMINAL_PAD)));
            s.view.origin = origin;
            s.view.cell = cell;
            build_frame(s, &font, &colors, focused, origin, cell, window)
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.session.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.session.clone()), cx);
        let colors = Colors::new(self.palette);
        window.paint_quad(fill(bounds, colors.bg));
        let scale = window.scale_factor();
        let (origin, cell) = (frame.origin, frame.cell);
        let x_of = |col: usize| px((f32::from(origin.x + cell.width * col as f32) * scale).round() / scale);
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for (i, row) in frame.rows.iter().enumerate() {
                let y = origin.y + cell.height * i as f32;
                let band =
                    |c0: usize, c1: usize| Bounds::from_corners(point(x_of(c0), y), point(x_of(c1), y + cell.height));
                for &(c0, c1, color) in &row.bgs {
                    window.paint_quad(fill(band(c0, c1), color));
                }
                if let Some(Some((c0, c1))) = frame.selected.get(i) {
                    window.paint_quad(fill(band(*c0, *c1), colors.selection));
                }
                for (col, line) in &row.texts {
                    let _ = line.paint(point(x_of(*col), y), cell.height, TextAlign::Left, None, window, cx);
                }
            }
            if let Some((row, col, width, shape, glyph)) = frame.cursor.take() {
                let at = point(x_of(col), origin.y + cell.height * row as f32);
                let r = Bounds::new(at, size(cell.width * width, cell.height));
                let thin = px(2.0f32.max(1.0 / scale));
                match (self.focused, shape) {
                    (false, _) => window.paint_quad(outline(r, colors.cursor, gpui::BorderStyle::Solid)),
                    (true, CursorShape::Block) => {
                        window.paint_quad(fill(r, colors.cursor));
                        if let Some(glyph) = glyph {
                            let _ = glyph.paint(at, cell.height, TextAlign::Left, None, window, cx);
                        }
                    }
                    (true, CursorShape::Underline) => {
                        let line = Bounds::new(point(r.left(), r.bottom() - thin), size(r.size.width, thin));
                        window.paint_quad(fill(line, colors.cursor));
                    }
                    (true, CursorShape::Bar) => {
                        window.paint_quad(fill(Bounds::new(at, size(thin, cell.height)), colors.cursor))
                    }
                }
                if let Some(marked) = frame.marked.take() {
                    let w = marked.width;
                    window.paint_quad(fill(Bounds::new(at, size(w, cell.height)), colors.bg));
                    let _ = marked.paint(at, cell.height, TextAlign::Left, None, window, cx);
                }
            }
        });
        let _ = frame.cols;
        let rows = std::mem::take(&mut frame.rows);
        self.session.update(cx, |s, _| s.view.rows = rows);
    }
}

/// Stamps the visible rows, rebuilds the changed ones and collects selection and cursor.
fn build_frame(
    s: &mut TermSession,
    font: &Font,
    colors: &Colors,
    focused: bool,
    origin: Point<Pixels>,
    cell: Size<Pixels>,
    window: &mut Window,
) -> Frame {
    let mut rows = std::mem::take(&mut s.view.rows);
    let key = (colors.key, m::TERMINAL_FONT.to_bits(), window.scale_factor().to_bits());
    if s.view.cache_key != key {
        rows.clear();
        s.view.cache_key = key;
    }
    let selection = s.view.selection.map(|sel| sel.range());
    let marked = s.marked.clone();
    let mut t = super::io::lock(&s.term);
    let (cols, lines) = (t.cols(), t.lines());
    s.view.scroll = s.view.scroll.min(t.history_len());
    let scroll = s.view.scroll;
    t.stamp_rows(scroll);
    rows.resize_with(lines, RowCache::default);
    let mut selected = Vec::with_capacity(lines);
    for (i, cache) in rows.iter_mut().enumerate() {
        let row = t.view_row(scroll, i);
        if cache.stamp != row.stamp() {
            build_row(row, colors, font, cell.width, cache, window);
            cache.stamp = row.stamp();
        }
        selected.push(selection.and_then(|(a, b)| {
            let line = t.view_line(scroll, i);
            (a.0..=b.0).contains(&line).then(|| {
                let c0 = if line == a.0 { a.1 } else { 0 };
                let c1 = if line == b.0 { (b.1 + 1).min(cols) } else { cols };
                (c0, c1)
            })
        }));
    }
    let mut cursor = None;
    let mut marked_line = None;
    if scroll == 0 && t.modes().cursor_visible {
        let (row, col, shape) = t.cursor();
        let line = t.view_row(0, row);
        let here = line.cells()[col];
        let width = if here.attrs & Cell::WIDE != 0 { 2.0 } else { 1.0 };
        let glyph = (focused && shape == CursorShape::Block && here.ch != ' ').then(|| {
            let (_, bg) = colors.resolve(&here);
            let text: String = std::iter::once(here.ch).chain(line.marks(&here).chars()).collect();
            shape_run(window, text.into(), font.clone(), bg, None, None)
        });
        cursor = Some((row, col, width, shape, glyph));
        marked_line = marked.filter(|m| !m.is_empty()).map(|m| {
            let underline = Some(UnderlineStyle { color: Some(colors.fg.into()), thickness: px(1.0), wavy: false });
            shape_run(window, m.into(), font.clone(), colors.fg, underline, None)
        });
    }
    Frame { rows, selected, cursor, marked: marked_line, origin, cell, cols }
}

/// Characters the monospace font draws one cell wide: a run of them keeps the grid.
fn grid_safe(c: char) -> bool {
    c.is_ascii() || ('\u{a0}'..='\u{17f}').contains(&c) || ('\u{2500}'..='\u{259f}').contains(&c)
}

#[derive(Clone, Copy, PartialEq)]
struct RunStyle {
    fg: Rgba,
    bold: bool,
    underline: bool,
    strike: bool,
    italic: bool,
}

/// How the characters of one text run are placed: as the font lays them out (they keep the grid), or each one at
/// its cell (one or two cells wide) whatever the fallback font's advance – a run of Cyrillic, Greek or CJK is shaped
/// in one call, not one per character.
#[derive(Clone, Copy, PartialEq)]
enum Placing {
    Font,
    Cells(usize),
}

fn build_row(row: &Row, colors: &Colors, font: &Font, cell_width: Pixels, cache: &mut RowCache, window: &Window) {
    cache.bgs.clear();
    cache.texts.clear();
    let mut run = String::new();
    let (mut run_col, mut run_style, mut run_placing) = (0, None, Placing::Font);
    // The run holds a cell with zero-width characters: such a cell is a run of its own, so an emoji sequence the
    // font draws as several glyphs cannot push the cells after it out of the grid.
    let mut run_marked = false;
    let force = |placing| match placing {
        Placing::Font => None,
        Placing::Cells(cells) => Some(cell_width * cells as f32),
    };
    let cells = row.cells();
    let mut col = 0;
    while col < cells.len() {
        let cell = &cells[col];
        if cell.attrs & Cell::SPACER != 0 {
            col += 1;
            continue;
        }
        let width = if cell.attrs & Cell::WIDE != 0 { 2 } else { 1 };
        let (fg, bg) = colors.resolve(cell);
        if bg != colors.bg {
            match cache.bgs.last_mut() {
                Some(last) if last.1 == col && last.2 == bg => last.1 = col + width,
                _ => cache.bgs.push((col, col + width, bg)),
            }
        }
        let style = RunStyle {
            fg,
            bold: cell.attrs & Cell::BOLD != 0,
            underline: cell.attrs & Cell::UNDERLINE != 0,
            strike: cell.attrs & Cell::STRIKE != 0,
            italic: cell.attrs & Cell::ITALIC != 0,
        };
        let marks = row.marks(cell);
        let marked = !marks.is_empty();
        let plain = width == 1 && !marked && grid_safe(cell.ch);
        let placing = if plain { Placing::Font } else { Placing::Cells(width) };
        if run_marked || marked || run_style != Some(style) || run_placing != placing {
            flush(window, font, &mut run, run_col, run_style, force(run_placing), cache);
            run_col = col;
            run_style = Some(style);
            run_placing = placing;
        }
        run_marked = marked;
        run.push(cell.ch);
        run.push_str(marks);
        col += width;
    }
    flush(window, font, &mut run, run_col, run_style, force(run_placing), cache);
}

/// `force`: the distance from one character to the next ([`Placing::Cells`]), `None`: as the font lays them out.
fn flush(
    window: &Window,
    font: &Font,
    run: &mut String,
    col: usize,
    style: Option<RunStyle>,
    force: Option<Pixels>,
    cache: &mut RowCache,
) {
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
    let mut f = font.clone();
    if style.bold {
        f.weight = FontWeight::BOLD;
    }
    if style.italic {
        f.style = FontStyle::Italic;
    }
    let underline =
        style.underline.then(|| UnderlineStyle { color: Some(style.fg.into()), thickness: px(1.0), wavy: false });
    let strike = style.strike.then(|| StrikethroughStyle { thickness: px(1.0), color: Some(style.fg.into()) });
    let line = shape_run_placed(window, SharedString::from(text.to_owned()), f, style.fg, underline, strike, force);
    cache.texts.push((col, line));
    run.clear();
}

fn shape_run(
    window: &Window,
    text: SharedString,
    font: Font,
    color: Rgba,
    underline: Option<UnderlineStyle>,
    strikethrough: Option<StrikethroughStyle>,
) -> ShapedLine {
    shape_run_placed(window, text, font, color, underline, strikethrough, None)
}

/// `force`: every character starts this far after the one before (GPUI keeps combining marks with their base).
fn shape_run_placed(
    window: &Window,
    text: SharedString,
    font: Font,
    color: Rgba,
    underline: Option<UnderlineStyle>,
    strikethrough: Option<StrikethroughStyle>,
    force: Option<Pixels>,
) -> ShapedLine {
    let run = TextRun { len: text.len(), font, color: color.into(), background_color: None, underline, strikethrough };
    window.text_system().shape_line(text, px(m::TERMINAL_FONT), &[run], force)
}
