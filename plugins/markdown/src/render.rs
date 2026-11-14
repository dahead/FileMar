//! Markdown as styled lines: headings, bullet lists, quotes, fenced code blocks, and inline code and **bold** inside
//! a line. filemar adds the bullet in front of list items and sets code lines in its monospace font.

use filemar_plugin_api::{DocLine, LineStyle, SpanStyle};

pub fn markdown(text: &str) -> Vec<DocLine> {
    let mut lines = Vec::new();
    let mut in_code = false;
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            lines.push(DocLine::new(LineStyle::Code, line));
            continue;
        }
        let hashes = trimmed.chars().take_while(|&c| c == '#').count();
        let doc_line = if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            DocLine::new(LineStyle::Heading(hashes as u8), trimmed[hashes..].trim())
        } else if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            // Two spaces of indentation are one step.
            let level = ((line.len() - trimmed.len()) / 2).min(8) as u8;
            DocLine { style: LineStyle::Bullet(level), spans: inline(item), image: None }
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            DocLine {
                style: LineStyle::Quote,
                spans: vec![(quote.trim_start().to_owned(), SpanStyle::Secondary)],
                image: None,
            }
        } else {
            DocLine { style: LineStyle::Body, spans: inline(line), image: None }
        };
        lines.push(doc_line);
    }
    lines
}

/// `code` spans and **bold** inside a line; neighboring runs of one style are merged.
fn inline(line: &str) -> Vec<(String, SpanStyle)> {
    let mut spans: Vec<(String, SpanStyle)> = Vec::new();
    let mut push = |s: &str, style: SpanStyle| {
        if s.is_empty() {
            return;
        }
        match spans.last_mut() {
            Some((text, last)) if *last == style => text.push_str(s),
            _ => spans.push((s.to_owned(), style)),
        }
    };
    let mut rest = line;
    while !rest.is_empty() {
        let next = rest.find(['`', '*']).unwrap_or(rest.len());
        push(&rest[..next], SpanStyle::Text);
        rest = &rest[next..];
        if let Some(code) = rest.strip_prefix('`')
            && let Some(end) = code.find('`')
        {
            push(&code[..end], SpanStyle::Code);
            rest = &code[end + 1..];
        } else if let Some(bold) = rest.strip_prefix("**")
            && let Some(end) = bold.find("**")
        {
            push(&bold[..end], SpanStyle::Accent);
            rest = &bold[end + 2..];
        } else if !rest.is_empty() {
            push(&rest[..1], SpanStyle::Text);
            rest = &rest[1..];
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_bullets_quotes_and_code() {
        let lines = markdown("# Title\n- **a** `b`\n    * deep\n> said\n```\nlet x;\n```\nplain *star\n");
        assert_eq!(lines[0], DocLine::new(LineStyle::Heading(1), "Title"));
        assert_eq!(lines[1].style, LineStyle::Bullet(0));
        let a = ("a".to_owned(), SpanStyle::Accent);
        assert_eq!(lines[1].spans, [a, (" ".into(), SpanStyle::Text), ("b".into(), SpanStyle::Code)]);
        assert_eq!(lines[2].style, LineStyle::Bullet(2));
        assert_eq!(lines[3].spans, [("said".to_owned(), SpanStyle::Secondary)]);
        assert_eq!(lines[4], DocLine::new(LineStyle::Code, "let x;"));
        assert_eq!(lines[5].spans, [("plain *star".to_owned(), SpanStyle::Text)]);
        assert_eq!(lines.len(), 6);
    }

    #[test]
    fn a_hash_without_a_space_is_text() {
        assert_eq!(markdown("#tag")[0].style, LineStyle::Body);
    }
}
