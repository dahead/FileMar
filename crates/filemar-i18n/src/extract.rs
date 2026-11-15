//! Finds the message ids in Rust source: the string literal arguments of
//! - `t("area.name")` and `tf!("area.name", …)`: a text,
//! - `tn!("area.name", n, …)` (and the function `tn("area.name", n)`): a text with one form per plural form,
//! - `tr_mark!("area.name")`: a text translated later through a variable (tables of labels).
//!
//! The texts themselves are in the catalogs, English too. A comment containing `TRANSLATORS:` on the line of the
//! call or the lines just above it goes along to the translators. Test code (`#[cfg(test)] mod …`) is skipped.

/// One message id found in the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    /// A text with one form per plural form (`tn!`).
    pub plural: bool,
    /// For `tf!` and `tn!`: how many values fill the text's `{}` placeholders.
    pub args: Option<usize>,
    pub comment: Option<String>,
    /// 1-based line of the id.
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Ident(String),
    Punct(char),
    Str(String),
    /// A literal the extractor does not read (numbers, chars, raw and byte strings).
    Other,
}

/// The texts of `source`, in source order.
pub fn extract(source: &str) -> Result<Vec<Found>, String> {
    let (tokens, comments) = lex(source)?;
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if let Some(end) = skip_test_module(&tokens, i) {
            i = end;
            continue;
        }
        if let (Token::Ident(name), _) = &tokens[i]
            && let Some(found) = call(name, &tokens[i + 1..], &comments)
        {
            out.push(found);
        }
        i += 1;
    }
    Ok(out)
}

/// The id of a translation call at the start of `rest` (the tokens after the function name).
fn call(name: &str, rest: &[(Token, usize)], comments: &[(usize, String)]) -> Option<Found> {
    let bang = rest.first().is_some_and(|(t, _)| *t == Token::Punct('!'));
    let is_macro = match name {
        "t" => false,
        "tf" | "tr_mark" => true,
        "tn" => bang,
        _ => return None,
    };
    let rest = match (is_macro, bang) {
        (true, true) => &rest[1..],
        (true, false) => return None,
        (false, _) => rest,
    };
    let (Token::Punct('('), _) = rest.first()? else { return None };
    let (Token::Str(id), line) = rest.get(1)? else { return None };
    let args = match (name, is_macro) {
        ("tf", _) => Some(arguments(&rest[2..])),
        // `tn!(id, n)` fills in `n`, `tn!(id, n, a, b)` fills in `a` and `b`.
        ("tn", true) => Some(arguments(&rest[2..])).map(|n| if n > 1 { n - 1 } else { n }),
        _ => None,
    };
    Some(Found { id: id.clone(), plural: name == "tn", args, comment: comment_for(*line, comments), line: *line })
}

/// The number of comma-separated arguments in `rest` (the tokens after the id), up to the call's closing parenthesis.
fn arguments(rest: &[(Token, usize)]) -> usize {
    let (mut depth, mut count, mut pending) = (0usize, 0, false);
    for (token, _) in rest {
        match token {
            Token::Punct('(' | '[' | '{') => {
                depth += 1;
                pending = true;
            }
            Token::Punct(')' | ']' | '}') if depth == 0 => break,
            Token::Punct(')' | ']' | '}') => depth -= 1,
            Token::Punct(',') if depth == 0 => {
                count += usize::from(pending);
                pending = false;
            }
            _ => pending = true,
        }
    }
    count + usize::from(pending)
}

/// A `TRANSLATORS:` comment on `line` or ending on the line above.
fn comment_for(line: usize, comments: &[(usize, String)]) -> Option<String> {
    comments
        .iter()
        .rev()
        .find(|(end, text)| (*end == line || *end + 1 == line) && text.contains("TRANSLATORS:"))
        .map(|(_, text)| text.clone())
}

/// When the tokens at `i` start `#[cfg(test)]` (and more attributes) before an item (`mod tests { … }`,
/// `mod tests;`, a function), the index after that item.
fn skip_test_module(tokens: &[(Token, usize)], i: usize) -> Option<usize> {
    let words = ["#", "[", "cfg", "(", "test", ")", "]"];
    let matches = |at: usize, w: &str| match tokens.get(at).map(|(t, _)| t) {
        Some(Token::Ident(s)) => s == w,
        Some(Token::Punct(c)) => w.len() == 1 && w.starts_with(*c),
        _ => false,
    };
    if !words.iter().enumerate().all(|(k, w)| matches(i + k, w)) {
        return None;
    }
    let mut at = i + words.len();
    // Further attributes such as #[path = "…"].
    while matches(at, "#") && matches(at + 1, "[") {
        at = skip_group(tokens, at + 1, '[', ']')?;
    }
    let end = tokens[at..].iter().position(|(t, _)| matches!(t, Token::Punct('{' | ';')))? + at;
    if matches(end, ";") { Some(end + 1) } else { skip_group(tokens, end, '{', '}') }
}

/// The index after the group that opens with `open` at `at`.
fn skip_group(tokens: &[(Token, usize)], at: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (k, (token, _)) in tokens.iter().enumerate().skip(at) {
        match token {
            Token::Punct(c) if *c == open => depth += 1,
            Token::Punct(c) if *c == close => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(k + 1);
                }
            }
            _ => {}
        }
    }
    None
}

type Lexed = (Vec<(Token, usize)>, Vec<(usize, String)>);

/// The tokens with their lines, and the comments with the line they end on.
fn lex(source: &str) -> Result<Lexed, String> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut comments = Vec::new();
    let mut line = 1;
    let mut i = 0;
    let count_lines = |from: usize, to: usize| chars[from..to].iter().filter(|&&c| c == '\n').count();
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            comments.push((line, chars[start + 2..i].iter().collect::<String>().trim().to_owned()));
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            line += count_lines(start, i);
            comments.push((line, chars[start + 2..i.saturating_sub(2).max(start + 2)].iter().collect()));
        } else if c == '"' {
            let (text, end) = string(&chars, i + 1).ok_or_else(|| format!("line {line}: unterminated string"))?;
            tokens.push((Token::Str(text), line));
            line += count_lines(start, end);
            i = end;
        } else if (c == 'r' || c == 'b' || c == 'c') && raw_or_byte(&chars, i).is_some() {
            let end = raw_or_byte(&chars, i).unwrap_or(i + 1);
            tokens.push((Token::Other, line));
            line += count_lines(start, end);
            i = end;
        } else if c == '\'' {
            i = char_or_lifetime(&chars, i);
            tokens.push((Token::Other, line));
        } else if c.is_alphabetic() || c == '_' {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            tokens.push((Token::Ident(chars[start..i].iter().collect()), line));
        } else if c.is_ascii_digit() {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                i += 1;
            }
            tokens.push((Token::Other, line));
        } else {
            tokens.push((Token::Punct(c), line));
            i += 1;
        }
    }
    Ok((tokens, comments))
}

/// A normal string literal from just after its opening quote: its text and the index after the closing quote.
fn string(chars: &[char], mut i: usize) -> Option<(String, usize)> {
    let mut out = String::new();
    loop {
        match *chars.get(i)? {
            '"' => return Some((out, i + 1)),
            '\\' => {
                i += 1;
                match *chars.get(i)? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '0' => out.push('\0'),
                    '\n' => {
                        // A line continuation: the line break and the next line's leading white space vanish.
                        while chars.get(i + 1).is_some_and(|c| c.is_whitespace()) {
                            i += 1;
                        }
                    }
                    'u' => {
                        let close = chars[i..].iter().position(|&c| c == '}')? + i;
                        let hex: String = chars[i + 2..close].iter().filter(|&&c| c != '_').collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                        i = close;
                    }
                    'x' => {
                        let hex: String = chars.get(i + 1..i + 3)?.iter().collect();
                        out.push(char::from(u8::from_str_radix(&hex, 16).ok()?));
                        i += 2;
                    }
                    c => out.push(c),
                }
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
}

/// For a raw string (`r"…"`, `r#"…"#`), a byte or C string (`b"…"`, `br"…"`, `c"…"`) or a byte (`b'x'`) at `i`:
/// the index after it.
fn raw_or_byte(chars: &[char], i: usize) -> Option<usize> {
    if i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_') {
        return None;
    }
    let mut at = i + 1;
    if chars[i] != 'r' && chars.get(at) == Some(&'r') {
        at += 1;
    }
    let raw = chars[i] == 'r' || at == i + 2;
    if !raw {
        return match chars.get(at)? {
            '"' => string(chars, at + 1).map(|(_, end)| end),
            '\'' if chars[i] == 'b' => Some(char_or_lifetime(chars, at)),
            _ => None,
        };
    }
    let hashes = chars[at..].iter().take_while(|&&c| c == '#').count();
    at += hashes;
    if chars.get(at) != Some(&'"') {
        return None;
    }
    at += 1;
    loop {
        if chars.get(at)? == &'"' && chars[at + 1..].iter().take(hashes).filter(|&&c| c == '#').count() == hashes {
            return Some(at + 1 + hashes);
        }
        at += 1;
    }
}

/// The index after a char literal (`'x'`, `'\n'`, `'\u{2026}'`) or a lifetime / label (`'a`) at `i`.
fn char_or_lifetime(chars: &[char], i: usize) -> usize {
    match chars.get(i + 1) {
        // Past the escaped character, so '\'' ends at its last quote.
        Some('\\') => {
            chars.get(i + 3..).and_then(|r| r.iter().position(|&c| c == '\'')).map_or(chars.len(), |p| i + 4 + p)
        }
        Some(_) if chars.get(i + 2) == Some(&'\'') => i + 3,
        _ => {
            let mut at = i + 1;
            while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_') {
                at += 1;
            }
            at
        }
    }
}

#[cfg(test)]
#[path = "extract_tests.rs"]
mod tests;
