//! Rename patterns: `{name}`, `{n}`, `{date}` and `{today}` (tokens are case-insensitive; unknown `{...}` text stays
//! as typed), parsed once into a [`Pattern`] and expanded per item.

use super::Digits;
use std::fmt::Write;

/// One part of a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Text(String),
    /// The stem after search and replace.
    Name,
    /// The counter, zero-padded.
    Counter,
    /// The item's modified date.
    Date,
    Today,
}

/// A parsed rename pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Pattern(Vec<Token>);

/// What one item puts into its pattern.
pub(super) struct Fill<'a> {
    pub(super) name: &'a str,
    pub(super) counter: u32,
    pub(super) digits: Digits,
    pub(super) date: &'a str,
    pub(super) today: &'a str,
}

impl Pattern {
    pub(super) fn parse(text: &str) -> Pattern {
        let mut tokens = Vec::new();
        let mut literal = String::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            literal.push_str(&rest[..open]);
            rest = &rest[open..];
            let token = rest.find('}').and_then(|close| {
                let name = &rest[1..close];
                let token =
                    [("name", Token::Name), ("n", Token::Counter), ("date", Token::Date), ("today", Token::Today)]
                        .into_iter()
                        .find(|(word, _)| name.eq_ignore_ascii_case(word))?
                        .1;
                Some((token, close + 1))
            });
            match token {
                Some((token, len)) => {
                    if !literal.is_empty() {
                        tokens.push(Token::Text(std::mem::take(&mut literal)));
                    }
                    tokens.push(token);
                    rest = &rest[len..];
                }
                None => {
                    literal.push('{');
                    rest = &rest[1..];
                }
            }
        }
        literal.push_str(rest);
        if !literal.is_empty() {
            tokens.push(Token::Text(literal));
        }
        Pattern(tokens)
    }

    /// The pattern leaves the name as it is (empty, or only `{name}`).
    pub(super) fn keeps_name(&self) -> bool {
        matches!(&self.0[..], [] | [Token::Name])
    }

    pub(super) fn expand(&self, fill: &Fill<'_>) -> String {
        let mut out = String::new();
        for token in &self.0 {
            match token {
                Token::Text(text) => out.push_str(text),
                Token::Name => out.push_str(fill.name),
                Token::Counter => {
                    let _ = write!(out, "{:0width$}", fill.counter, width = fill.digits.width());
                }
                Token::Date => out.push_str(fill.date),
                Token::Today => out.push_str(fill.today),
            }
        }
        out
    }
}
