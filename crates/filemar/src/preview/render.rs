//! Drawing a loaded preview: images fitted into the area (never scaled up), plain text in the monospace font,
//! JSON with colored keys, strings and numbers, and Markdown with headings, lists, quotes and code blocks.

use super::load::Syntax;
use crate::theme::{Palette, metrics as m};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Rect, ScrollArea, Ui, vec2};

/// A text preview ready to draw (the layout job is built once per file).
pub struct TextView {
    pub job: LayoutJob,
    pub truncated: bool,
    /// Shown under the name.
    pub caption: Option<String>,
    /// Long lines wrap (not for tables and hex dumps, whose columns must stay aligned).
    pub wrap: bool,
    /// Laid out text for one wrap width (re-laid out only when the width changes).
    galley: Option<(f32, std::sync::Arc<egui::Galley>)>,
}

pub fn text_view(text: &str, syntax: Syntax, p: &Palette) -> TextView {
    let job = match syntax {
        Syntax::Plain => plain(text, p),
        Syntax::Json => json(text, p),
        Syntax::Markdown => markdown(text, p),
        Syntax::Code(style) => super::highlight::code(text, style, p),
        Syntax::Listing => listing(text, p),
        Syntax::Table => table(text, p),
        Syntax::Hex => hex(text, p),
    };
    let wrap = !matches!(syntax, Syntax::Table | Syntax::Hex);
    TextView { job, truncated: false, caption: None, wrap, galley: None }
}

fn mono() -> FontId {
    FontId::new(m::FONT_MONO, FontFamily::Monospace)
}

fn fmt(font: FontId, color: Color32) -> TextFormat {
    TextFormat { font_id: font, color, ..Default::default() }
}

fn plain(text: &str, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::single_section(text.to_owned(), fmt(mono(), p.text));
    job.wrap.max_width = f32::INFINITY;
    job
}

/// Folder and archive contents: folders (ending in a separator) in the text color, files dimmer, sizes dimmest.
fn listing(text: &str, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    for line in text.split_inclusive('\n') {
        match line.split_once("  ·  ") {
            Some((name, size)) => {
                job.append(name, 0.0, fmt(mono(), p.text_secondary));
                job.append("  ", 0.0, fmt(mono(), p.text_tertiary));
                job.append(size, 0.0, fmt(mono(), p.text_tertiary));
            }
            None => job.append(line, 0.0, fmt(mono(), p.text)),
        }
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

/// A table: the header line in the accent color.
fn table(text: &str, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    let (head, body) = text.split_once('\n').unwrap_or((text, ""));
    job.append(head, 0.0, fmt(mono(), p.accent));
    job.append("\n", 0.0, fmt(mono(), p.text));
    job.append(body, 0.0, fmt(mono(), p.text));
    job.wrap.max_width = f32::INFINITY;
    job
}

/// A hex dump: offsets and characters dimmer than the bytes.
fn hex(text: &str, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    for line in text.split_inclusive('\n') {
        let (offset, rest) = line.split_at(line.len().min(10));
        let split = rest.len().min(50);
        job.append(offset, 0.0, fmt(mono(), p.text_tertiary));
        job.append(&rest[..split], 0.0, fmt(mono(), p.text));
        job.append(&rest[split..], 0.0, fmt(mono(), p.text_secondary));
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

fn json(text: &str, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    let key = if p.dark { Color32::from_rgb(0x9C, 0xDC, 0xFE) } else { Color32::from_rgb(0x00, 0x51, 0x9E) };
    let string = if p.dark { Color32::from_rgb(0xCE, 0x91, 0x78) } else { Color32::from_rgb(0xA3, 0x15, 0x15) };
    let number = if p.dark { Color32::from_rgb(0xB5, 0xCE, 0xA8) } else { Color32::from_rgb(0x09, 0x86, 0x58) };
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut start = 0;
    let flush = |job: &mut LayoutJob, from: usize, to: usize, color: Color32| {
        if to > from {
            job.append(&text[from..to], 0.0, fmt(mono(), color));
        }
    };
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                flush(&mut job, start, i, p.text_secondary);
                let mut j = i + 1;
                while j < bytes.len() && bytes[j] != b'"' {
                    j += if bytes[j] == b'\\' { 2 } else { 1 };
                }
                let end = (j + 1).min(bytes.len());
                let rest = text[end..].trim_start();
                let color = if rest.starts_with(':') { key } else { string };
                flush(&mut job, i, end, color);
                i = end;
                start = i;
            }
            b'-' | b'0'..=b'9' => {
                flush(&mut job, start, i, p.text_secondary);
                let mut j = i + 1;
                while j < bytes.len() && matches!(bytes[j], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
                    j += 1;
                }
                flush(&mut job, i, j, number);
                i = j;
                start = i;
            }
            b't' | b'f' | b'n'
                if text[i..].starts_with("true") || text[i..].starts_with("false") || text[i..].starts_with("null") =>
            {
                flush(&mut job, start, i, p.text_secondary);
                let len = if text[i..].starts_with("false") { 5 } else { 4 };
                flush(&mut job, i, i + len, p.accent);
                i += len;
                start = i;
            }
            _ => i += 1,
        }
    }
    flush(&mut job, start, bytes.len(), p.text_secondary);
    job.wrap.max_width = f32::INFINITY;
    job
}

fn markdown(text: &str, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    let body = FontId::proportional(m::FONT_BODY);
    let mut in_code = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            let mut f = fmt(mono(), p.text);
            f.background = crate::theme::mix(p.content, p.text, 0.06);
            job.append(line, 0.0, f);
            job.append("\n", 0.0, fmt(mono(), p.text));
            continue;
        }
        let hashes = trimmed.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            let size = match hashes {
                1 => m::FONT_HEADING + 4.0,
                2 => m::FONT_HEADING,
                3 => m::FONT_BODY + 3.0,
                _ => m::FONT_BODY + 1.0,
            };
            job.append(trimmed[hashes..].trim(), 0.0, fmt(FontId::proportional(size), p.text));
            job.append("\n", 0.0, fmt(body.clone(), p.text));
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let indent = (line.len() - trimmed.len()) as f32 * 4.0;
            job.append("•  ", 8.0 + indent, fmt(body.clone(), p.text_secondary));
            inline(&mut job, item, &body, p);
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            job.append(quote.trim_start(), 12.0, fmt(body.clone(), p.text_secondary));
        } else {
            inline(&mut job, line, &body, p);
        }
        job.append("\n", 0.0, fmt(body.clone(), p.text));
    }
    job
}

/// `code` spans and **bold** inside a line.
fn inline(job: &mut LayoutJob, line: &str, body: &FontId, p: &Palette) {
    let mut rest = line;
    while !rest.is_empty() {
        let next = rest.find(['`', '*']).unwrap_or(rest.len());
        job.append(&rest[..next], 0.0, fmt(body.clone(), p.text));
        rest = &rest[next..];
        if let Some(code) = rest.strip_prefix('`')
            && let Some(end) = code.find('`')
        {
            let mut f = fmt(mono(), p.text);
            f.background = crate::theme::mix(p.content, p.text, 0.08);
            job.append(&code[..end], 0.0, f);
            rest = &code[end + 1..];
        } else if let Some(bold) = rest.strip_prefix("**")
            && let Some(end) = bold.find("**")
        {
            job.append(&bold[..end], 0.0, fmt(body.clone(), p.accent));
            rest = &bold[end + 2..];
        } else if !rest.is_empty() {
            job.append(&rest[..1], 0.0, fmt(body.clone(), p.text));
            rest = &rest[1..];
        }
    }
}

/// Draws a text preview in a scroll area filling `ui`.
pub fn show_text(ui: &mut Ui, view: &mut TextView, wrap: bool, p: &Palette) {
    ScrollArea::both().auto_shrink(false).id_salt("preview_text").show(ui, |ui| {
        let width = if wrap { ui.available_width().floor() } else { f32::INFINITY };
        let galley = match &view.galley {
            Some((w, g)) if *w == width => g.clone(),
            _ => {
                let mut job = view.job.clone();
                job.wrap.max_width = width;
                let g = ui.fonts_mut(|f| f.layout_job(job));
                view.galley = Some((width, g.clone()));
                g
            }
        };
        ui.label(galley);
        if view.truncated {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(filemar_core::i18n::t("Only the beginning of the file is shown."))
                    .color(p.text_tertiary)
                    .small(),
            );
        }
    });
}

/// Draws `texture` fitted into `rect` (centered, never scaled above its own size).
pub fn show_image(ui: &Ui, rect: Rect, texture: &egui::TextureHandle) {
    let size = texture.size_vec2() / ui.ctx().pixels_per_point();
    let scale = (rect.width() / size.x).min(rect.height() / size.y).min(1.0);
    let shown = Rect::from_center_size(rect.center(), size * scale);
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    ui.painter().image(texture.id(), shown, uv, Color32::WHITE);
}

/// A centered message (no preview, folder, error).
pub fn show_message(ui: &Ui, rect: Rect, text: &str, p: &Palette) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let pos = rect.center() - vec2(0.0, 10.0);
    ui.painter().text(pos, egui::Align2::CENTER_CENTER, text, font, p.text_tertiary);
}
