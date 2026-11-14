//! A text preview as styled lines, built on the preview worker: every line keeps its text and runs of token kinds
//! ([`Tok`]); the colors are picked when drawing, so a theme change needs no reload. Plain text and folder listings
//! are built here, documents of plugins (Markdown, code and data previews) in [`super::plugin`].

use gpui::SharedString;

/// What a run of text is; [`super::render`] maps it to a color and font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok {
    Text,
    Secondary,
    Tertiary,
    Accent,
    Comment,
    Str,
    Number,
    Keyword,
    /// Inline code in a document (monospace on a tinted background).
    Code,
    /// A line of a code block in a document.
    CodeBlock,
}

/// How a whole line is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    /// Monospace (plain text, listings, code and tables of plugins).
    Mono,
    /// Proportional body text (documents of plugins).
    Body,
    /// A heading of this level (1–6).
    Heading(u8),
    /// A list item indented by this many spaces.
    Bullet(u8),
    /// A quote.
    Quote,
}

pub struct DocLine {
    pub text: SharedString,
    /// Runs as (byte length, kind), covering `text`.
    pub spans: Vec<(u32, Tok)>,
    pub style: LineStyle,
    /// A picture of a plugin's document, drawn above the line's text (its caption).
    pub picture: Option<Picture>,
}

/// A picture in a document, as GPUI draws it.
#[derive(Clone)]
pub struct Picture {
    pub image: std::sync::Arc<gpui::RenderImage>,
    /// Its size in pixels.
    pub size: (u32, u32),
}

impl TextDoc {
    /// The pictures of the document (to free them from a window's texture atlas when it is no longer shown).
    pub fn pictures(&self) -> impl Iterator<Item = &std::sync::Arc<gpui::RenderImage>> {
        self.lines.iter().filter_map(|l| l.picture.as_ref().map(|p| &p.image))
    }
}

pub struct TextDoc {
    pub lines: Vec<DocLine>,
    /// Long lines wrap (not for tables and hex dumps, whose columns must stay aligned).
    pub wrap: bool,
    /// Characters of the longest line (width of the unwrapped view).
    pub max_chars: usize,
}

/// Appends text runs and splits them into lines.
pub struct DocBuilder {
    lines: Vec<DocLine>,
    text: String,
    spans: Vec<(u32, Tok)>,
    style: LineStyle,
    max_chars: usize,
    /// The picture of the current line.
    picture: Option<Picture>,
}

impl DocBuilder {
    pub fn new(style: LineStyle) -> Self {
        DocBuilder { lines: Vec::new(), text: String::new(), spans: Vec::new(), style, max_chars: 0, picture: None }
    }

    /// Style of the current line.
    pub fn style(&mut self, style: LineStyle) {
        self.style = style;
    }

    /// The current line shows `picture` above its text.
    pub fn picture(&mut self, picture: Picture) {
        self.picture = Some(picture);
    }

    /// Appends `s` (may contain line breaks) as `tok`.
    pub fn push(&mut self, s: &str, tok: Tok) {
        let mut parts = s.split('\n');
        if let Some(first) = parts.next() {
            self.run(first, tok);
        }
        for part in parts {
            self.end_line();
            self.run(part, tok);
        }
    }

    fn run(&mut self, s: &str, tok: Tok) {
        let s = s.strip_suffix('\r').unwrap_or(s);
        if s.is_empty() {
            return;
        }
        self.text.push_str(s);
        match self.spans.last_mut() {
            Some((len, t)) if *t == tok => *len += s.len() as u32,
            _ => self.spans.push((s.len() as u32, tok)),
        }
    }

    /// Ends the current line (keeps the style for the next one unless changed).
    pub fn end_line(&mut self) {
        let text = std::mem::take(&mut self.text);
        self.max_chars = self.max_chars.max(text.chars().count());
        let spans = std::mem::take(&mut self.spans);
        let picture = self.picture.take();
        self.lines.push(DocLine { text: text.into(), spans, style: self.style, picture });
    }

    pub fn finish(mut self, wrap: bool) -> TextDoc {
        if !self.text.is_empty() || !self.spans.is_empty() || self.picture.is_some() {
            self.end_line();
        }
        // A trailing line break leaves no empty last line (like an editor).
        TextDoc { lines: self.lines, wrap, max_chars: self.max_chars }
    }
}

pub fn plain(text: &str) -> TextDoc {
    let mut b = DocBuilder::new(LineStyle::Mono);
    b.push(text, Tok::Text);
    b.finish(true)
}

/// Folder contents: folders (ending in a separator) in the text color, files dimmer, sizes dimmest.
pub fn listing(text: &str) -> TextDoc {
    let mut b = DocBuilder::new(LineStyle::Mono);
    for line in text.lines() {
        match line.split_once("  ·  ") {
            Some((name, size)) => {
                b.push(name, Tok::Secondary);
                b.push("  ", Tok::Tertiary);
                b.push(size, Tok::Tertiary);
            }
            None => b.push(line, Tok::Text),
        }
        b.end_line();
    }
    b.finish(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_splits_lines_and_merges_runs() {
        let mut b = DocBuilder::new(LineStyle::Mono);
        b.push("ab", Tok::Text);
        b.push("c\nd", Tok::Text);
        b.push("e", Tok::Str);
        let doc = b.finish(true);
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].text.as_ref(), "abc");
        assert_eq!(doc.lines[0].spans, [(3, Tok::Text)]);
        assert_eq!(doc.lines[1].spans, [(1, Tok::Text), (1, Tok::Str)]);
        assert_eq!(doc.max_chars, 3);
    }
}
