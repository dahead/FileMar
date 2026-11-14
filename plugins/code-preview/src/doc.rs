//! Building a preview document: text runs in their styles, split into lines at line breaks, neighboring runs of one
//! style merged.

use filemar_plugin_api::{DocLine, LineStyle, SpanStyle};

pub struct Builder {
    lines: Vec<DocLine>,
    spans: Vec<(String, SpanStyle)>,
}

impl Builder {
    pub fn new() -> Self {
        Builder { lines: Vec::new(), spans: Vec::new() }
    }

    /// Appends `s` (may contain line breaks) in `style`.
    pub fn push(&mut self, s: &str, style: SpanStyle) {
        let mut parts = s.split('\n');
        if let Some(first) = parts.next() {
            self.run(first, style);
        }
        for part in parts {
            self.end_line();
            self.run(part, style);
        }
    }

    fn run(&mut self, s: &str, style: SpanStyle) {
        let s = s.strip_suffix('\r').unwrap_or(s);
        if s.is_empty() {
            return;
        }
        match self.spans.last_mut() {
            Some((text, last)) if *last == style => text.push_str(s),
            _ => self.spans.push((s.to_owned(), style)),
        }
    }

    /// Ends the current line; every line is set in the monospace font.
    pub fn end_line(&mut self) {
        let spans = std::mem::take(&mut self.spans);
        self.lines.push(DocLine { style: LineStyle::Mono, spans, image: None });
    }

    /// The lines; a trailing line break leaves no empty last line (like an editor).
    pub fn finish(mut self) -> Vec<DocLine> {
        if !self.spans.is_empty() {
            self.end_line();
        }
        self.lines
    }
}

/// A trailing note in the secondary color, after an empty line.
pub fn note(lines: &mut Vec<DocLine>, text: String) {
    lines.push(DocLine::default());
    lines.push(DocLine { style: LineStyle::Body, spans: vec![(text, SpanStyle::Secondary)], image: None });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_and_merges_runs() {
        let mut b = Builder::new();
        b.push("ab", SpanStyle::Text);
        b.push("c\r\nd", SpanStyle::Text);
        b.push("e", SpanStyle::String);
        b.push("\n", SpanStyle::Text);
        let lines = b.finish();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].spans, [("abc".to_owned(), SpanStyle::Text)]);
        assert_eq!(lines[1].spans, [("d".to_owned(), SpanStyle::Text), ("e".to_owned(), SpanStyle::String)]);
    }
}
