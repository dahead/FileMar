//! Light syntax highlighting for source code in the preview: comments, strings, numbers and keywords, with one
//! generic tokenizer per comment style (no grammar per language – fast and good enough for a glance).

use crate::theme::{Palette, metrics as m};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId};

/// How a language writes comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentStyle {
    /// `// line` and `/* block */` (Rust, C, C#, Java, JS, Go, …).
    Slashes,
    /// `# line` (shell, Python, TOML, YAML, Ruby, PowerShell).
    Hash,
    /// `-- line` (SQL, Lua).
    Dashes,
    /// `<!-- block -->` (XML, HTML, SVG).
    Markup,
}

/// The comment style for a file extension, if it is source code.
pub fn style_of(ext: &str) -> Option<CommentStyle> {
    Some(match ext {
        "rs" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java" | "kt" | "go" | "js" | "ts" | "tsx" | "jsx"
        | "swift" | "gradle" | "css" | "jsonc" | "dart" | "scala" => CommentStyle::Slashes,
        "sh" | "bash" | "zsh" | "fish" | "py" | "rb" | "toml" | "yaml" | "yml" | "ps1" | "psm1" | "conf" | "cfg"
        | "ini" | "properties" | "env" | "gitignore" | "gitattributes" | "editorconfig" | "desktop" | "service"
        | "r" | "pl" | "nix" | "mk" | "cmake" => CommentStyle::Hash,
        "sql" | "lua" | "hs" => CommentStyle::Dashes,
        "xml" | "html" | "htm" | "svg" | "xaml" | "csproj" | "props" | "vue" => CommentStyle::Markup,
        _ => return None,
    })
}

const KEYWORDS: &[&str] = &[
    "and",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "def",
    "default",
    "do",
    "elif",
    "else",
    "enum",
    "export",
    "extern",
    "false",
    "fi",
    "finally",
    "fn",
    "for",
    "foreach",
    "from",
    "func",
    "function",
    "if",
    "impl",
    "import",
    "in",
    "interface",
    "let",
    "local",
    "loop",
    "match",
    "mod",
    "mut",
    "namespace",
    "new",
    "nil",
    "None",
    "not",
    "null",
    "or",
    "package",
    "private",
    "pub",
    "public",
    "return",
    "select",
    "self",
    "Self",
    "static",
    "struct",
    "switch",
    "then",
    "this",
    "throw",
    "trait",
    "true",
    "True",
    "False",
    "try",
    "type",
    "typeof",
    "use",
    "using",
    "var",
    "void",
    "where",
    "while",
    "with",
    "yield",
    "SELECT",
    "FROM",
    "WHERE",
    "INSERT",
    "UPDATE",
    "DELETE",
    "CREATE",
    "TABLE",
    "JOIN",
    "ORDER",
    "GROUP",
    "BY",
    "AND",
    "OR",
    "NOT",
    "NULL",
    "VALUES",
];

struct Colors {
    text: Color32,
    comment: Color32,
    string: Color32,
    number: Color32,
    keyword: Color32,
}

fn colors(p: &Palette) -> Colors {
    let rgb = Color32::from_rgb;
    if p.dark {
        Colors {
            text: p.text,
            comment: rgb(0x6A, 0x99, 0x55),
            string: rgb(0xCE, 0x91, 0x78),
            number: rgb(0xB5, 0xCE, 0xA8),
            keyword: rgb(0x56, 0x9C, 0xD6),
        }
    } else {
        Colors {
            text: p.text,
            comment: rgb(0x00, 0x80, 0x00),
            string: rgb(0xA3, 0x15, 0x15),
            number: rgb(0x09, 0x86, 0x58),
            keyword: rgb(0x00, 0x00, 0xFF),
        }
    }
}

/// `text` highlighted for `style`.
pub fn code(text: &str, style: CommentStyle, p: &Palette) -> LayoutJob {
    let c = colors(p);
    let font = FontId::new(m::FONT_MONO, FontFamily::Monospace);
    let mut job = LayoutJob::default();
    let put = |job: &mut LayoutJob, s: &str, color: Color32| {
        if !s.is_empty() {
            job.append(s, 0.0, TextFormat { font_id: font.clone(), color, ..Default::default() });
        }
    };
    let (line_comment, block): (&str, Option<(&str, &str)>) = match style {
        CommentStyle::Slashes => ("//", Some(("/*", "*/"))),
        CommentStyle::Hash => ("#", None),
        CommentStyle::Dashes => ("--", None),
        CommentStyle::Markup => ("\u{0}", Some(("<!--", "-->"))),
    };
    let mut rest = text;
    let mut plain_start = rest;
    let mut plain_len = 0;
    while !rest.is_empty() {
        let token_end = if rest.starts_with(line_comment) {
            Some((rest.find('\n').unwrap_or(rest.len()), c.comment))
        } else if let Some((open, close)) = block.filter(|(open, _)| rest.starts_with(open)) {
            Some((rest[open.len()..].find(close).map_or(rest.len(), |e| open.len() + e + close.len()), c.comment))
        } else if rest.starts_with(['"', '\'', '`']) && !apostrophe(rest, style) {
            Some((string_end(rest), c.string))
        } else if rest.starts_with(|ch: char| ch.is_ascii_digit()) && !prev_is_word(plain_start, plain_len) {
            Some((
                rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '.' || ch == '_')).unwrap_or(rest.len()),
                c.number,
            ))
        } else if rest.starts_with(|ch: char| ch.is_alphabetic() || ch == '_') && !prev_is_word(plain_start, plain_len)
        {
            let end = rest.find(|ch: char| !(ch.is_alphanumeric() || ch == '_')).unwrap_or(rest.len());
            KEYWORDS.contains(&&rest[..end]).then_some((end, c.keyword)).or(Some((end, c.text)))
        } else {
            None
        };
        match token_end {
            Some((end, color)) => {
                put(&mut job, &plain_start[..plain_len], c.text);
                put(&mut job, &rest[..end], color);
                rest = &rest[end..];
                plain_start = rest;
                plain_len = 0;
            }
            None => {
                let ch = rest.chars().next().map_or(1, char::len_utf8);
                plain_len += ch;
                rest = &rest[ch..];
            }
        }
    }
    put(&mut job, &plain_start[..plain_len], c.text);
    job.wrap.max_width = f32::INFINITY;
    job
}

/// A `'` that does not start a string: in markup, and in C-like code anything but a short char literal
/// (Rust lifetimes like `'static`).
fn apostrophe(s: &str, style: CommentStyle) -> bool {
    match style {
        CommentStyle::Markup => s.starts_with('\''),
        CommentStyle::Slashes => s.starts_with('\'') && !(string_end(s) <= 4 && s[..string_end(s)].ends_with('\'')),
        _ => false,
    }
}

/// End of a string literal starting at `s[0]` (escapes skipped; ends at the line end if unclosed).
fn string_end(s: &str) -> usize {
    let quote = s.as_bytes()[0];
    let bytes = s.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'\n' if quote != b'`' => return i,
            b if b == quote => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len().min(s.len())
}

/// The character before the current position is part of a word (so `x1` or `a_b` are not split).
fn prev_is_word(plain: &str, len: usize) -> bool {
    plain[..len].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections(text: &str, style: CommentStyle) -> Vec<String> {
        let c = Color32::GRAY;
        let p = Palette {
            dark: true,
            window: c,
            layer: c,
            content: c,
            popup: c,
            text: c,
            text_secondary: c,
            text_tertiary: c,
            divider: c,
            accent: c,
        };
        let job = code(text, style, &p);
        job.sections.iter().map(|s| text_of(&job, s)).collect()
    }

    fn text_of(job: &LayoutJob, s: &egui::text::LayoutSection) -> String {
        job.text[s.byte_range.start.0..s.byte_range.end.0].to_owned()
    }

    #[test]
    fn splits_comments_strings_and_words() {
        // Neighbors with the same color form one section (egui merges them).
        assert_eq!(
            sections("let x = \"a\\\"b\"; // hi\n", CommentStyle::Slashes),
            ["let", " x = ", "\"a\\\"b\"", "; ", "// hi", "\n"]
        );
        assert_eq!(sections("# c\nkey = 1", CommentStyle::Hash), ["# c", "\nkey = ", "1"]);
    }

    #[test]
    fn string_end_stops_at_the_line_end() {
        assert_eq!(string_end("\"open\nnext"), 5);
        assert_eq!(string_end("'a\\'b' x"), 6);
        assert!(apostrophe("'static str", CommentStyle::Slashes));
        assert!(!apostrophe("'a' x", CommentStyle::Slashes));
    }
}
