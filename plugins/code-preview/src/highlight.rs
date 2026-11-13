//! Light syntax highlighting for source code: comments, strings, numbers and keywords, with one generic tokenizer
//! per comment style (no grammar per language – fast and good enough for a glance).

use crate::doc::Builder;
use filemar_plugin_api::{DocLine, SpanStyle};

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

/// Extensions of source code by comment style.
const LANGUAGES: [(CommentStyle, &[&str]); 4] = [
    (
        CommentStyle::Slashes,
        &[
            "rs", "c", "h", "cpp", "hpp", "cc", "cs", "java", "kt", "go", "js", "ts", "tsx", "jsx", "swift", "gradle",
            "css", "jsonc", "dart", "scala",
        ],
    ),
    (
        CommentStyle::Hash,
        &[
            "sh",
            "bash",
            "zsh",
            "fish",
            "py",
            "rb",
            "toml",
            "yaml",
            "yml",
            "ps1",
            "psm1",
            "conf",
            "cfg",
            "ini",
            "properties",
            "env",
            "gitignore",
            "gitattributes",
            "editorconfig",
            "desktop",
            "service",
            "r",
            "pl",
            "nix",
            "mk",
            "cmake",
        ],
    ),
    (CommentStyle::Dashes, &["sql", "lua", "hs"]),
    (CommentStyle::Markup, &["xml", "html", "htm", "svg", "xaml", "csproj", "props", "vue"]),
];

/// The comment style for a (lowercase) file extension, if it is source code.
pub fn style_of(ext: &str) -> Option<CommentStyle> {
    LANGUAGES.iter().find(|(_, exts)| exts.contains(&ext)).map(|(style, _)| *style)
}

/// Every extension of source code.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().flat_map(|(_, exts)| exts.iter().copied())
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

/// `text` highlighted for `style`.
pub fn code(text: &str, style: CommentStyle) -> Vec<DocLine> {
    let mut job = Builder::new();
    let put = |job: &mut Builder, s: &str, tok: SpanStyle| job.push(s, tok);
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
            Some((rest.find('\n').unwrap_or(rest.len()), SpanStyle::Comment))
        } else if let Some((open, close)) = block.filter(|(open, _)| rest.starts_with(open)) {
            Some((
                rest[open.len()..].find(close).map_or(rest.len(), |e| open.len() + e + close.len()),
                SpanStyle::Comment,
            ))
        } else if rest.starts_with(['"', '\'', '`']) && !apostrophe(rest, style) {
            Some((string_end(rest), SpanStyle::String))
        } else if rest.starts_with(|ch: char| ch.is_ascii_digit()) && !prev_is_word(plain_start, plain_len) {
            Some((
                rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '.' || ch == '_')).unwrap_or(rest.len()),
                SpanStyle::Number,
            ))
        } else if rest.starts_with(|ch: char| ch.is_alphabetic() || ch == '_') && !prev_is_word(plain_start, plain_len)
        {
            let end = rest.find(|ch: char| !(ch.is_alphanumeric() || ch == '_')).unwrap_or(rest.len());
            KEYWORDS.contains(&&rest[..end]).then_some((end, SpanStyle::Keyword)).or(Some((end, SpanStyle::Text)))
        } else {
            None
        };
        match token_end {
            Some((end, tok)) => {
                put(&mut job, &plain_start[..plain_len], SpanStyle::Text);
                put(&mut job, &rest[..end], tok);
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
    put(&mut job, &plain_start[..plain_len], SpanStyle::Text);
    job.finish()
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

    /// The runs of `text` as strings (neighbors of the same kind form one run).
    fn sections(text: &str, style: CommentStyle) -> Vec<String> {
        code(text, style).into_iter().flat_map(|line| line.spans.into_iter().map(|(s, _)| s)).collect()
    }

    #[test]
    fn splits_comments_strings_and_words() {
        assert_eq!(
            sections("let x = \"a\\\"b\"; // hi\n", CommentStyle::Slashes),
            ["let", " x = ", "\"a\\\"b\"", "; ", "// hi"]
        );
        assert_eq!(sections("# c\nkey = 1", CommentStyle::Hash), ["# c", "key = ", "1"]);
    }

    #[test]
    fn string_end_stops_at_the_line_end() {
        assert_eq!(string_end("\"open\nnext"), 5);
        assert_eq!(string_end("'a\\'b' x"), 6);
        assert!(apostrophe("'static str", CommentStyle::Slashes));
        assert!(!apostrophe("'a' x", CommentStyle::Slashes));
    }
}
