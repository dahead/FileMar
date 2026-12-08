//! Painting a terminal: the session's element tree (focus, key context, pointer handlers) and the grid as a custom
//! GPUI element – backgrounds, selection, text and cursor on monospace cells. Laying it out starts the shell once it
//! has a size and tells a running shell when the size changes. The rows' shaping is [`super::rows`].

use super::colors::Colors;
use super::rows::{self, RowCaches, ShapedFor};
use super::session::TermSession;
use super::shell::Shell;
use super::view::{TermView, Unit};
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use filemar_platform::pty::PtySize;
use filemar_term::{CellPos, CursorShape, CursorState, Term};
use filemar_ui_base::theme::{Palette, metrics as m, mono::mono_font};
use gpui::{
    App, Bounds, Context, CursorStyle, Element, ElementId, ElementInputHandler, Entity, Font, GlobalElementId,
    InteractiveElement as _, IntoElement, LayoutId, MouseButton, ParentElement as _, Pixels, Point, Render, Rgba,
    ShapedLine, Size, Style, Styled as _, TextAlign, UnderlineStyle, Window, div, fill, outline, point, px, relative,
    size,
};

impl Render for TermSession {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let focus = self.focus_handle().clone();
        let focused = focus.is_focused(window);
        let tracker = self.drag_tracker(cx);
        div()
            .id(("terminal", self.id().get()))
            .size_full()
            .track_focus(&focus)
            .key_context(crate::widgets::KeyContext::Terminal.as_str())
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll_wheel(cx.listener(Self::scroll_wheel))
            .child(TerminalElement { session: cx.entity(), palette: p, focused })
            .children(tracker)
    }
}

/// The terminal font and the size of one cell (height snapped to whole device pixels so rows do not blur).
fn metrics(window: &Window) -> (Font, Size<Pixels>) {
    let font = mono_font(window);
    let ts = window.text_system();
    let id = ts.resolve_font(&font);
    let w = ts.advance(id, px(m::TERMINAL_FONT), 'M').map_or(px(m::TERMINAL_FONT * 0.6), |s| s.width);
    let scale = window.scale_factor();
    let h = (m::TERMINAL_FONT * 1.2 * scale).ceil() / scale;
    (font, size(w, px(h)))
}

/// Columns and rows that fit into `bounds`.
fn grid_size(bounds: Bounds<Pixels>, cell: Size<Pixels>) -> (u16, u16) {
    let w = f32::from(bounds.size.width) - 2.0 * m::TERMINAL_PAD;
    let h = f32::from(bounds.size.height) - 2.0 * m::TERMINAL_PAD;
    let cols = (w / f32::from(cell.width)).floor().clamp(2.0, 1000.0) as u16;
    let rows = (h / f32::from(cell.height)).floor().clamp(1.0, 500.0) as u16;
    (cols, rows)
}

/// The grid of one session.
struct TerminalElement {
    session: Entity<TermSession>,
    palette: &'static Palette,
    focused: bool,
}

impl IntoElement for TerminalElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

/// What prepaint hands to paint: the row caches (taken from the view and put back after painting), the selected
/// columns per row and the cursor.
struct Frame {
    rows: RowCaches,
    selected: Vec<Option<(usize, usize)>>,
    cursor: Option<(usize, usize, f32, CursorShape, Option<ShapedLine>)>,
    marked: Option<ShapedLine>,
    origin: Point<Pixels>,
    cell: Size<Pixels>,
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
        let settings = SettingsStore::read(cx);
        // Only a session that has not started yet needs the shells.
        let shells = if self.session.read(cx).shell().started() {
            None
        } else {
            Discovery::get(cx).shell_list(&settings.terminal.custom_shells)
        };
        let colors = Colors::new(self.palette);
        let focused = self.focused;
        self.session.update(cx, |s, _| {
            let (shell, view) = s.parts_mut();
            let size = PtySize { cols, rows };
            if view.take_size(size) && shell.started() {
                shell.resize(size);
            }
            shell.ensure_started(shells.as_deref(), size);
            let scale = window.scale_factor();
            let snap = |v: Pixels| px((f32::from(v) * scale).round() / scale);
            let origin =
                point(snap(bounds.origin.x + px(m::TERMINAL_PAD)), snap(bounds.origin.y + px(m::TERMINAL_PAD)));
            view.place(origin, cell);
            build_frame(view, shell, &font, &colors, focused, window)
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
        let focus = self.session.read(cx).focus_handle().clone();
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
                for &(c0, c1, color) in row.bgs() {
                    window.paint_quad(fill(band(c0, c1), color));
                }
                if let Some(Some((c0, c1))) = frame.selected.get(i) {
                    window.paint_quad(fill(band(*c0, *c1), colors.selection));
                }
                for (col, line) in row.texts() {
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
        let rows = std::mem::take(&mut frame.rows);
        self.session.update(cx, |s, _| s.view_mut().put_rows(rows));
    }
}

/// The cursor as read from the emulator: row, column, cells wide, shape, and the character under a block cursor
/// with its background (shaped after the lock is released).
type CursorRead = (usize, usize, f32, CursorShape, Option<(String, Rgba)>);

/// Stamps the visible rows, rebuilds the changed ones and collects selection and cursor. The emulator is locked only
/// while the frame's data is read and the changed rows are copied; shaping runs after that.
fn build_frame(
    view: &mut TermView,
    shell: &Shell,
    font: &Font,
    colors: &Colors,
    focused: bool,
    window: &mut Window,
) -> Frame {
    let (origin, cell) = (view.origin(), view.cell());
    let mut rows = view.take_rows();
    let shaped_for = ShapedFor { colors: *colors, font_size: px(m::TERMINAL_FONT), scale: window.scale_factor() };
    let selection = view.selection_range();
    let (selected, cursor) = {
        let mut t = shell.term();
        read_frame(view, &mut t, &mut rows, shaped_for, selection, focused, colors)
    };
    rows.shape_copied(colors, font, cell.width, window);
    let cursor = cursor.map(|(row, col, width, shape, glyph)| {
        let glyph = glyph.map(|(text, bg)| rows::shape_run(window, text.into(), font.clone(), bg, None, None));
        (row, col, width, shape, glyph)
    });
    let marked = view.marked().filter(|m| !m.is_empty() && cursor.is_some()).map(|m| {
        let underline = Some(UnderlineStyle { color: Some(colors.fg.into()), thickness: px(1.0), wavy: false });
        rows::shape_run(window, m.to_owned().into(), font.clone(), colors.fg, underline, None)
    });
    Frame { rows, selected, cursor, marked, origin, cell }
}

/// The locked part of [`build_frame`]: stamps the visible rows, copies the changed ones and reads the selected
/// columns per row and the cursor.
fn read_frame(
    view: &mut TermView,
    t: &mut Term,
    rows: &mut RowCaches,
    shaped_for: ShapedFor,
    selection: Option<Unit>,
    focused: bool,
    colors: &Colors,
) -> (Vec<Option<(usize, usize)>>, Option<CursorRead>) {
    let (cols, lines) = (t.cols(), t.lines());
    let scroll = view.clamp_scroll(t.history_len());
    t.stamp_rows(scroll);
    rows.prepare(shaped_for, lines);
    let mut selected = Vec::with_capacity(lines);
    for i in 0..lines {
        rows.copy_changed(i, t.view_row(scroll, i));
        selected.push(selection.and_then(|(a, b)| {
            let line = t.view_line(scroll, i);
            (a.line..=b.line).contains(&line).then(|| {
                let c0 = if line == a.line { a.col } else { 0 };
                let c1 = if line == b.line { (b.col + 1).min(cols) } else { cols };
                (c0, c1)
            })
        }));
    }
    if scroll != 0 || !t.modes().cursor_visible {
        return (selected, None);
    }
    let CursorState { pos: CellPos { row, col }, shape } = t.cursor();
    let line = t.view_row(0, row);
    let here = line.cells()[col];
    let width = here.width().cells() as f32;
    let glyph = (focused && shape == CursorShape::Block && here.ch != ' ').then(|| {
        let (_, bg) = colors.resolve(&here);
        (std::iter::once(here.ch).chain(line.marks(&here).unwrap_or_default().chars()).collect(), bg)
    });
    (selected, Some((row, col, width, shape, glyph)))
}
