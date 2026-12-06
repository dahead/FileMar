//! Reading and writing gettext catalogs (`.po` / `.pot`). Supported: translator (`# `) and extracted (`#.`)
//! comments, the `fuzzy` flag, `msgctxt`, `msgid`, `msgid_plural`, `msgstr` and `msgstr[N]`, strings continued on
//! the next lines, and the escapes `\\ \" \n \t \r`. Source references (`#:`), previous ids (`#|`) and obsolete
//! entries (`#~`) are skipped. Fuzzy entries are kept but count as untranslated.

use std::fmt::Write;

/// One text of a catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) context: Option<String>,
    /// The message id (the key, e.g. `cmd.copy_path`).
    pub(crate) id: String,
    /// `Some` makes this a plural entry with one string per plural form (filemar repeats the id here).
    pub(crate) plural: Option<String>,
    /// The translations: one for a plain entry, one per plural form for a plural entry. Empty strings are missing.
    pub(crate) strings: Vec<String>,
    /// Comments of the translators (`# `), kept as they are.
    pub(crate) notes: Vec<String>,
    /// Comments from the source (`#.`, "TRANSLATORS:" comments next to the text).
    pub(crate) comments: Vec<String>,
    pub(crate) fuzzy: bool,
}

impl Entry {
    /// Whether every string of the entry is translated (and the entry is not fuzzy).
    pub(crate) fn translated(&self) -> bool {
        !self.fuzzy && !self.strings.is_empty() && self.strings.iter().all(|s| !s.is_empty())
    }
}

/// A whole catalog: the header fields and the entries in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Catalog {
    /// Translator comments above the header.
    pub(crate) notes: Vec<String>,
    /// Header fields (`Language`, `Plural-Forms`, …) in file order.
    pub(crate) header: Vec<(String, String)>,
    pub(crate) entries: Vec<Entry>,
}

/// A syntax error, with its 1-based line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxError {
    pub(crate) line: usize,
    pub(crate) kind: Syntax,
}

/// What is wrong at the line of a [`SyntaxError`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Syntax {
    BrokenString,
    StringWithoutKeyword,
    KeywordWithoutString,
    BadPluralIndex,
    UnknownKeyword(String),
    MsgidTwice,
    PluralFormsOutOfOrder,
    /// The entry of this id has no `msgstr`.
    NoMsgstr(String),
    /// The entry of this id has `msgstr[N]` but no `msgid_plural`.
    PluralStringsWithoutPlural(String),
    SecondHeader,
    /// The file ends inside an entry.
    UnfinishedEntry,
}

impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            Syntax::BrokenString => f.write_str("broken string"),
            Syntax::StringWithoutKeyword => f.write_str("string without a keyword"),
            Syntax::KeywordWithoutString => f.write_str("keyword without a string"),
            Syntax::BadPluralIndex => f.write_str("bad plural index"),
            Syntax::UnknownKeyword(word) => write!(f, "unknown keyword {word}"),
            Syntax::MsgidTwice => f.write_str("msgid twice"),
            Syntax::PluralFormsOutOfOrder => f.write_str("plural forms out of order"),
            Syntax::NoMsgstr(id) => write!(f, "no msgstr for \"{id}\""),
            Syntax::PluralStringsWithoutPlural(id) => write!(f, "msgstr[N] without msgid_plural for \"{id}\""),
            Syntax::SecondHeader => f.write_str("a second header"),
            Syntax::UnfinishedEntry => f.write_str("entry without msgstr at the end"),
        }
    }
}

impl std::error::Error for SyntaxError {}

impl Catalog {
    /// The value of header field `name` (case-insensitive name).
    pub(crate) fn field(&self, name: &str) -> Option<&str> {
        self.header.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// Sets header field `name`, adding it at the end when it is missing.
    pub(crate) fn set_field(&mut self, name: &str, value: &str) {
        match self.header.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
            Some((_, v)) => *v = value.to_owned(),
            None => self.header.push((name.to_owned(), value.to_owned())),
        }
    }

    /// Parses the text of a `.po` / `.pot` file.
    pub(crate) fn parse(text: &str) -> Result<Catalog, SyntaxError> {
        let mut parser = Parser::default();
        for (i, line) in text.lines().enumerate() {
            parser.line(line.trim(), i + 1)?;
        }
        parser.finish(text.lines().count())?;
        Ok(parser.catalog)
    }

    /// The catalog as `.po` text.
    pub(crate) fn write(&self) -> String {
        let mut out = String::with_capacity(64 * self.entries.len() + 256);
        for note in &self.notes {
            push_comment(&mut out, "#", note);
        }
        out.push_str("msgid \"\"\nmsgstr \"\"\n");
        for (k, v) in &self.header {
            out.push('"');
            escape(&format!("{k}: {v}\n"), &mut out);
            out.push_str("\"\n");
        }
        for e in &self.entries {
            out.push('\n');
            for note in &e.notes {
                push_comment(&mut out, "#", note);
            }
            for comment in &e.comments {
                push_comment(&mut out, "#.", comment);
            }
            if e.fuzzy {
                out.push_str("#, fuzzy\n");
            }
            if let Some(context) = &e.context {
                keyword(&mut out, "msgctxt", context);
            }
            keyword(&mut out, "msgid", &e.id);
            match &e.plural {
                Some(plural) => {
                    keyword(&mut out, "msgid_plural", plural);
                    for (i, s) in e.strings.iter().enumerate() {
                        keyword(&mut out, &format!("msgstr[{i}]"), s);
                    }
                }
                None => keyword(&mut out, "msgstr", e.strings.first().map_or("", String::as_str)),
            }
        }
        out
    }
}

fn push_comment(out: &mut String, prefix: &str, text: &str) {
    out.push_str(prefix);
    if !text.is_empty() {
        out.push(' ');
        out.push_str(text);
    }
    out.push('\n');
}

fn keyword(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, "{name} \"");
    escape(value, out);
    out.push_str("\"\n");
}

fn escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
}

/// Which string the continuation lines (`"…"`) add to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Context,
    Id,
    Plural,
    Str(usize),
}

#[derive(Default)]
struct Parser {
    catalog: Catalog,
    entry: Entry,
    /// Whether the current entry has any keyword yet.
    started: bool,
    field: Option<Field>,
    has_header: bool,
}

impl Parser {
    fn line(&mut self, line: &str, n: usize) -> Result<(), SyntaxError> {
        let err = |kind: Syntax| SyntaxError { line: n, kind };
        if line.is_empty() {
            return Ok(());
        }
        if let Some(comment) = line.strip_prefix('#') {
            if self.after_strings() {
                self.flush(n)?;
            }
            if let Some(text) = comment.strip_prefix('.') {
                self.entry.comments.push(text.trim().to_owned());
            } else if let Some(flags) = comment.strip_prefix(',') {
                self.entry.fuzzy |= flags.split(',').any(|f| f.trim() == "fuzzy");
            } else if !comment.starts_with([':', '|', '~']) {
                self.entry.notes.push(comment.strip_prefix(' ').unwrap_or(comment).trim_end().to_owned());
            }
            return Ok(());
        }
        if line.starts_with('"') {
            let value = unquote(line).ok_or_else(|| err(Syntax::BrokenString))?;
            let field = self.field.ok_or_else(|| err(Syntax::StringWithoutKeyword))?;
            self.target(field).push_str(&value);
            return Ok(());
        }
        let (word, rest) = line.split_once(char::is_whitespace).ok_or_else(|| err(Syntax::KeywordWithoutString))?;
        let value = unquote(rest.trim()).ok_or_else(|| err(Syntax::BrokenString))?;
        let field = match word {
            "msgctxt" => Field::Context,
            "msgid" => Field::Id,
            "msgid_plural" => Field::Plural,
            "msgstr" => Field::Str(0),
            _ => match word.strip_prefix("msgstr[").and_then(|w| w.strip_suffix(']')) {
                Some(i) => Field::Str(i.parse().map_err(|_| err(Syntax::BadPluralIndex))?),
                None => return Err(err(Syntax::UnknownKeyword(word.to_owned()))),
            },
        };
        if matches!(field, Field::Context | Field::Id) && self.after_strings() {
            self.flush(n)?;
        }
        if field == Field::Id && self.started && self.field != Some(Field::Context) {
            return Err(err(Syntax::MsgidTwice));
        }
        if let Field::Str(i) = field
            && i != self.entry.strings.len()
        {
            return Err(err(Syntax::PluralFormsOutOfOrder));
        }
        if let Field::Str(_) = field {
            self.entry.strings.push(String::new());
        }
        self.started = true;
        self.field = Some(field);
        if field == Field::Plural {
            self.entry.plural = Some(String::new());
        } else if field == Field::Context {
            self.entry.context = Some(String::new());
        }
        self.target(field).push_str(&value);
        Ok(())
    }

    fn after_strings(&self) -> bool {
        matches!(self.field, Some(Field::Str(_)))
    }

    fn target(&mut self, field: Field) -> &mut String {
        match field {
            Field::Context => self.entry.context.get_or_insert_default(),
            Field::Id => &mut self.entry.id,
            Field::Plural => self.entry.plural.get_or_insert_default(),
            Field::Str(i) => &mut self.entry.strings[i],
        }
    }

    /// Ends the current entry (the header when it is the first one with an empty id).
    fn flush(&mut self, n: usize) -> Result<(), SyntaxError> {
        let entry = std::mem::take(&mut self.entry);
        let started = std::mem::take(&mut self.started);
        self.field = None;
        if !started {
            // Comments at the end of the file.
            return Ok(());
        }
        if entry.strings.is_empty() {
            return Err(SyntaxError { line: n, kind: Syntax::NoMsgstr(entry.id) });
        }
        if entry.plural.is_none() && entry.strings.len() != 1 {
            return Err(SyntaxError { line: n, kind: Syntax::PluralStringsWithoutPlural(entry.id) });
        }
        if entry.id.is_empty() && entry.context.is_none() {
            if self.has_header || !self.catalog.entries.is_empty() {
                return Err(SyntaxError { line: n, kind: Syntax::SecondHeader });
            }
            self.has_header = true;
            self.catalog.notes = entry.notes;
            for field in entry.strings[0].lines() {
                if let Some((k, v)) = field.split_once(':') {
                    self.catalog.header.push((k.trim().to_owned(), v.trim().to_owned()));
                }
            }
            return Ok(());
        }
        self.catalog.entries.push(entry);
        Ok(())
    }

    fn finish(&mut self, lines: usize) -> Result<(), SyntaxError> {
        if self.started && !self.after_strings() {
            return Err(SyntaxError { line: lines, kind: Syntax::UnfinishedEntry });
        }
        self.flush(lines)
    }
}

/// The text of a quoted string with its escapes resolved; `None` when it is not one quoted string.
fn unquote(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(match chars.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                c @ ('\\' | '"') => c,
                _ => return None,
            }),
            '"' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}
