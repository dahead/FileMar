//! The rows' paint cache of a terminal view: each visible row keeps its shaped text runs and background runs, keyed
//! by the row's stamp, so rows that did not change since the last frame cost no shaping and no allocation. A changed
//! row is first copied out of the emulator (while it is locked) and shaped from the copy after the lock is released,
//! so the shell's reader thread never waits for text shaping. Text runs
//! break at style changes and at characters that may come from a fallback font (other widths), which are placed at
//! their own cell instead.

use super::colors::Colors;
use filemar_term::{Attrs, Row};
use filemar_ui_base::theme::metrics as m;
use gpui::{
    Font, FontStyle, FontWeight, Pixels, Rgba, ShapedLine, SharedString, StrikethroughStyle, TextRun, UnderlineStyle,
    Window, px,
};

/// One visible row as painted last.
#[derive(Default)]
pub(super) struct RowCache {
    stamp: u64,
    /// Background runs that differ from the default background: first column, end column, color.
    bgs: Vec<(usize, usize, Rgba)>,
    /// Text runs: first column and the shaped text.
    texts: Vec<(usize, ShapedLine)>,
    /// The row as copied out of the emulator (its allocation is reused for the next copy).
    copy: Option<Row>,
    /// `copy` changed and is not shaped yet.
    pending: bool,
}

impl RowCache {
    /// Background runs that differ from the default background: first column, end column, color.
    pub(super) fn bgs(&self) -> &[(usize, usize, Rgba)] {
        &self.bgs
    }

    /// Text runs: first column and the shaped text.
    pub(super) fn texts(&self) -> &[(usize, ShapedLine)] {
        &self.texts
    }
}

/// What rows are shaped for: shaped text is only good for these colors, this font size and this window scale.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ShapedFor {
    pub(super) colors: Colors,
    pub(super) font_size: Pixels,
    pub(super) scale: f32,
}

/// The visible rows' caches and what they were shaped for (`None`: nothing shaped yet).
#[derive(Default)]
pub(crate) struct RowCaches {
    rows: Vec<RowCache>,
    shaped_for: Option<ShapedFor>,
}

impl RowCaches {
    /// Ready for `lines` rows shaped for `shaped_for`: everything is dropped when that changed.
    pub(super) fn prepare(&mut self, shaped_for: ShapedFor, lines: usize) {
        if self.shaped_for != Some(shaped_for) {
            self.rows.clear();
            self.shaped_for = Some(shaped_for);
        }
        self.rows.resize_with(lines, RowCache::default);
    }

    /// Copies row `i` of the emulator unless it was shaped for its stamp (called while the emulator is locked).
    pub(super) fn copy_changed(&mut self, i: usize, row: &Row) {
        let cache = &mut self.rows[i];
        if cache.stamp == row.stamp() {
            return;
        }
        match &mut cache.copy {
            Some(copy) => copy.clone_from(row),
            None => cache.copy = Some(row.clone()),
        }
        cache.stamp = row.stamp();
        cache.pending = true;
    }

    /// Shapes the rows copied by [`RowCaches::copy_changed`] (after the emulator's lock was released).
    pub(super) fn shape_copied(&mut self, colors: &Colors, font: &Font, cell_width: Pixels, window: &Window) {
        for cache in &mut self.rows {
            if !std::mem::take(&mut cache.pending) {
                continue;
            }
            let Some(row) = cache.copy.take() else { continue };
            build_row(&row, colors, font, cell_width, cache, window);
            cache.copy = Some(row);
        }
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, RowCache> {
        self.rows.iter()
    }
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
        if cell.is_tail() {
            col += 1;
            continue;
        }
        let width = cell.width().cells();
        let (fg, bg) = colors.resolve(cell);
        if bg != colors.bg {
            match cache.bgs.last_mut() {
                Some(last) if last.1 == col && last.2 == bg => last.1 = col + width,
                _ => cache.bgs.push((col, col + width, bg)),
            }
        }
        let style = RunStyle {
            fg,
            bold: cell.attrs.contains(Attrs::BOLD),
            underline: cell.attrs.contains(Attrs::UNDERLINE),
            strike: cell.attrs.contains(Attrs::STRIKE),
            italic: cell.attrs.contains(Attrs::ITALIC),
        };
        let marks = row.marks(cell);
        let marked = marks.is_some();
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
        run.push_str(marks.unwrap_or_default());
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

pub(super) fn shape_run(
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
