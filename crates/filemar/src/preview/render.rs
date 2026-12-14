//! Drawing a loaded preview: text as a virtual list of styled lines (only the lines in view are shaped; long lines
//! wrap unless columns must stay aligned, then the view scrolls sideways), images ([`super::image_view`]), messages
//! and the loading indicator.

use super::doc::{DocLine, LineStyle, TextDoc, Tok};
use super::scroll::ScrollKey;
use filemar_i18n::t;
use filemar_ui_base::theme::{Palette, metrics as m, mix, mono::mono_font};
use gpui::{
    AnyElement, App, Font, InteractiveElement as _, IntoElement, ListAlignment, ListOffset, ListState,
    ParentElement as _, Rgba, ScrollHandle, StatefulInteractiveElement as _, Styled as _, StyledText, TextRun, Window,
    div, list, point, px, relative, rgb,
};
use std::rc::Rc;

/// How far one arrow key scrolls a text, before the zoom: about a line of body text.
const SCROLL_LINE: f32 = 20.0;
/// How far one arrow key scrolls a text sideways, before the zoom.
const SCROLL_SIDEWAYS: f32 = 40.0;

/// A loaded text: its styled lines, the caption, the virtual list showing them.
pub(crate) struct TextView {
    doc: Rc<TextDoc>,
    caption: Option<String>,
    list: ListState,
    /// The sideways scroll of a text whose columns stay aligned (it does not wrap).
    sideways: ScrollHandle,
    /// The zoom its lines were measured at (another zoom measures them again).
    zoom: f32,
}

impl TextView {
    /// `truncated`: only the beginning of the file was read (a note follows the lines).
    pub(crate) fn new(doc: TextDoc, truncated: bool, caption: Option<String>, zoom: f32) -> Self {
        let rows = doc.lines.len() + usize::from(truncated);
        let list = ListState::new(rows, ListAlignment::Top, px(400.0));
        TextView { doc: Rc::new(doc), caption, list, sideways: ScrollHandle::new(), zoom }
    }

    /// Moves the text by `key`: a line, a page (the height shown, less a line), to the start or the end; sideways
    /// only where the text does not wrap. Whether it moved.
    pub(crate) fn scroll(&self, key: ScrollKey) -> bool {
        let line = px(SCROLL_LINE * self.zoom);
        let page = (self.list.viewport_bounds().size.height - line).max(line);
        match key {
            ScrollKey::Up => self.list.scroll_by(-line),
            ScrollKey::Down => self.list.scroll_by(line),
            ScrollKey::PageUp => self.list.scroll_by(-page),
            ScrollKey::PageDown => self.list.scroll_by(page),
            ScrollKey::Home => self.list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.0) }),
            ScrollKey::End => self.list.scroll_to_end(),
            ScrollKey::Left | ScrollKey::Right if self.doc.wrap => return false,
            ScrollKey::Left | ScrollKey::Right => {
                let step = px(SCROLL_SIDEWAYS * self.zoom);
                let offset = self.sideways.offset();
                let x = if key == ScrollKey::Left { offset.x + step } else { offset.x - step };
                let x = x.clamp(-self.sideways.max_offset().x.max(px(0.0)), px(0.0));
                self.sideways.set_offset(point(x, offset.y));
            }
        }
        true
    }

    /// The summary of a folder, archive or table.
    pub(crate) fn caption(&self) -> Option<String> {
        self.caption.clone()
    }
}

/// Syntax colors (VS Code's Dark+ / Light+).
struct SyntaxColors {
    comment: u32,
    string: u32,
    number: u32,
    keyword: u32,
    key: u32,
}

const DARK: SyntaxColors =
    SyntaxColors { comment: 0x6A9955, string: 0xCE9178, number: 0xB5CEA8, keyword: 0x569CD6, key: 0x9CDCFE };
const LIGHT: SyntaxColors =
    SyntaxColors { comment: 0x008000, string: 0xA31515, number: 0x098658, keyword: 0x0000FF, key: 0x00519E };

fn color(tok: Tok, p: &Palette) -> Rgba {
    let s = p.brightness.dark_or(&DARK, &LIGHT);
    match tok {
        Tok::Text | Tok::Code | Tok::CodeBlock => p.text,
        Tok::Secondary => p.text_secondary,
        Tok::Tertiary => p.text_tertiary,
        Tok::Accent => p.accent,
        Tok::Comment => rgb(s.comment),
        Tok::Str => rgb(s.string),
        Tok::Number => rgb(s.number),
        Tok::Keyword => rgb(s.keyword),
        Tok::Key => rgb(s.key),
    }
}

/// One line of a text preview, its sizes times `zoom`.
fn line_element(line: &DocLine, p: &Palette, body: &Font, mono: &Font, zoom: f32) -> AnyElement {
    let base = if line.style == LineStyle::Mono { mono } else { body };
    let runs: Vec<TextRun> = line
        .spans
        .iter()
        .map(|&(len, tok)| {
            let code = matches!(tok, Tok::Code | Tok::CodeBlock);
            TextRun {
                len: len as usize,
                font: if code { mono.clone() } else { base.clone() },
                color: color(tok, p).into(),
                background_color: code.then(|| mix(p.content, p.text, 0.07).into()),
                underline: None,
                strikethrough: None,
            }
        })
        .collect();
    let (size, indent) = match line.style {
        LineStyle::Mono => (m::FONT_MONO, 0.0),
        LineStyle::Body => (m::FONT_BODY, 0.0),
        LineStyle::Heading(1) => (m::FONT_HEADING + 4.0, 0.0),
        LineStyle::Heading(2) => (m::FONT_HEADING, 0.0),
        LineStyle::Heading(3) => (m::FONT_BODY + 3.0, 0.0),
        LineStyle::Heading(_) => (m::FONT_BODY + 1.0, 0.0),
        LineStyle::Bullet(indent) => (m::FONT_BODY, 8.0 + f32::from(indent) * 4.0),
        LineStyle::Quote => (m::FONT_BODY, 12.0),
    };
    let text = if line.text.is_empty() { " ".into() } else { line.text.clone() };
    let runs = if line.text.is_empty() {
        vec![TextRun {
            len: 1,
            font: base.clone(),
            color: p.text.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }]
    } else {
        runs
    };
    let line_height = if line.style == LineStyle::Mono { 1.25 } else { 1.4 };
    div()
        .pl(px(indent * zoom))
        .text_size(px(size * zoom))
        .line_height(relative(line_height))
        .child(StyledText::new(text).with_runs(runs))
        .into_any_element()
}

pub(crate) fn text_view(view: &mut TextView, zoom: f32, p: &'static Palette, window: &Window) -> AnyElement {
    if view.zoom != zoom {
        view.zoom = zoom;
        view.list.remeasure();
    }
    let doc: Rc<TextDoc> = view.doc.clone();
    let body = window.text_style().font();
    let mono = mono_font(window);
    let wrap = doc.wrap;
    let lines = doc.lines.len();
    let rows = list(view.list.clone(), move |i, window, _cx: &mut App| {
        if i >= lines {
            return div()
                .pt(px(8.0))
                .text_size(px(m::FONT_SMALL * zoom))
                .text_color(p.text_tertiary)
                .child(t("preview.only_beginning_file_shown"))
                .into_any_element();
        }
        let _ = window;
        let el = line_element(&doc.lines[i], p, &body, &mono, zoom);
        if wrap { el } else { div().whitespace_nowrap().child(el).into_any_element() }
    })
    .size_full();
    if wrap {
        return rows.into_any_element();
    }
    // Columns stay aligned: as wide as the longest line, scrolling sideways.
    let advance = window
        .text_system()
        .advance(window.text_system().resolve_font(&mono_font(window)), px(m::FONT_MONO * zoom), 'M')
        .map_or(px(m::FONT_MONO * zoom * 0.6), |s| s.width);
    let width = advance * (view.doc.max_chars as f32 + 2.0);
    div()
        .id("preview_hscroll")
        .size_full()
        .overflow_x_scroll()
        .track_scroll(&view.sideways)
        .child(div().h_full().min_w(width).child(rows))
        .into_any_element()
}

/// A centered message (no preview, folder, error).
pub(crate) fn message(text: impl Into<gpui::SharedString>, p: &Palette) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .pb(px(20.0))
        .text_color(p.text_tertiary)
        .child(text.into())
        .into_any_element()
}

/// The loading indicator: three dots pulsing in turn (animation frames only while it is shown).
pub(crate) fn spinner(p: &Palette) -> AnyElement {
    let dot = |i: usize| {
        let color = p.text_tertiary;
        filemar_ui_base::anim::looping(div().size(px(6.0)).rounded_full().bg(color), m::SPINNER_PERIOD, move |d, t| {
            let phase = (t - i as f32 / 3.0).rem_euclid(1.0);
            d.opacity(0.25 + 0.75 * (1.0 - (phase * 2.0 - 1.0).abs()))
        })
    };
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .child(dot(0))
        .child(dot(1))
        .child(dot(2))
        .into_any_element()
}
