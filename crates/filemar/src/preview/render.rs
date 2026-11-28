//! Drawing a loaded preview: text as a virtual list of styled lines (only the lines in view are shaped; long lines
//! wrap unless columns must stay aligned, then the view scrolls sideways), images ([`super::image_view`]), messages
//! and the loading indicator.

use super::doc::{DocLine, LineStyle, TextDoc, Tok};
use super::{Content, HasPreview, Preview, TextView};
use crate::theme::{Palette, metrics as m, mix, mono::mono_font};
use filemar_i18n::t;
use filemar_platform::preview_host::HostState;
use gpui::{
    AnyElement, App, Context, Font, InteractiveElement as _, IntoElement, ParentElement as _, Rgba,
    StatefulInteractiveElement as _, Styled as _, StyledText, TextRun, Window, canvas, div, list, px, relative, rgb,
};
use std::rc::Rc;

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
    let s = if p.dark { &DARK } else { &LIGHT };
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

fn text_view(view: &mut TextView, zoom: f32, p: &'static Palette, window: &Window) -> AnyElement {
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
        .child(div().h_full().min_w(width).child(rows))
        .into_any_element()
}

/// A centered message (no preview, folder, error).
pub(super) fn message(text: impl Into<gpui::SharedString>, p: &Palette) -> AnyElement {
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
pub(super) fn spinner(p: &Palette) -> AnyElement {
    let dot = |i: usize| {
        let color = p.text_tertiary;
        crate::anim::looping(div().size(px(6.0)).rounded_full().bg(color), m::SPINNER_PERIOD, move |d, t| {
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

impl Preview {
    /// The preview itself, filling its parent; `empty` is shown when nothing is selected.
    pub(crate) fn body<V: HasPreview>(
        &mut self,
        empty: &str,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> AnyElement {
        self.free_retired(window);
        let zoom = self.zoom;
        match &mut self.content {
            Content::Nothing => message(empty.to_owned(), p),
            Content::Loading => spinner(p),
            Content::Message(text) => message(text.clone(), p),
            Content::Image(view) => div().size_full().p(px(8.0)).child(view.element(cx)).into_any_element(),
            Content::Text(view) => text_view(view, zoom, p, window),
            Content::Native(_) => {
                let area = self.native_area.clone();
                let below = match self.native_state {
                    HostState::Failed => message(t("preview.no_preview_available"), p),
                    HostState::Shown => div().into_any_element(),
                    HostState::Hidden | HostState::Loading => spinner(p),
                };
                // The canvas reports where the native window goes.
                div()
                    .size_full()
                    .relative()
                    .child(below)
                    .child(canvas(move |bounds, _, _| area.set(Some(bounds)), |_, _, _, _| {}).absolute().size_full())
                    .into_any_element()
            }
        }
    }
}
