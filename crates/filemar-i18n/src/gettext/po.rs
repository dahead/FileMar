//! Reading and writing gettext catalogs (`.po` / `.pot`). Supported: translator (`# `) and extracted (`#.`)
//! comments, the `fuzzy` flag, `msgctxt`, `msgid`, `msgid_plural`, `msgstr` and `msgstr[N]`, strings continued on
//! the next lines, and the escapes `\\ \" \n \t \r`. Source references (`#:`), previous ids (`#|`) and obsolete
//! entries (`#~`) are skipped. Fuzzy entries are kept but count as untranslated.

use super::header::Header;
use super::id::MessageId;
use std::fmt::Write;

/// The translations of an entry. An empty string is a missing text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Texts {
    Single(String),
    /// One text per plural form of the language; `id_plural` is the entry's `msgid_plural` (filemar repeats the id
    /// there).
    Plural {
        id_plural: String,
        forms: Vec<String>,
    },
}

impl Texts {
    /// The untranslated texts of a plural entry of `id` with `forms` plural forms.
    pub(crate) fn plural_of(id: &MessageId, forms: usize) -> Texts {
        Texts::Plural { id_plural: id.as_str().to_owned(), forms: vec![String::new(); forms] }
    }

    pub(crate) fn is_plural(&self) -> bool {
        matches!(self, Texts::Plural { .. })
    }

    /// The texts: one, or one per plural form.
    pub(crate) fn strings(&self) -> &[String] {
        match self {
            Texts::Single(text) => std::slice::from_ref(text),
            Texts::Plural { forms, .. } => forms,
        }
    }

    fn strings_mut(&mut self) -> &mut [String] {
        match self {
            Texts::Single(text) => std::slice::from_mut(text),
            Texts::Plural { forms, .. } => forms,
        }
    }

    /// The first text, when it is there.
    pub(crate) fn first(&self) -> Option<&str> {
        self.strings().first().filter(|s| !s.is_empty()).map(String::as_str)
    }

    /// Whether no text is missing.
    fn complete(&self) -> bool {
        let strings = self.strings();
        !strings.is_empty() && strings.iter().all(|s| !s.is_empty())
    }

    /// The same kind of texts, untranslated, for a language with `forms` plural forms.
    pub(crate) fn blank(&self, forms: usize) -> Texts {
        match self {
            Texts::Single(_) => Texts::Single(String::new()),
            Texts::Plural { id_plural, .. } => {
                Texts::Plural { id_plural: id_plural.clone(), forms: vec![String::new(); forms] }
            }
        }
    }

    /// Takes the texts of `old`, form by form, as far as both have them.
    pub(crate) fn fill_from(&mut self, old: &Texts) {
        for (to, from) in self.strings_mut().iter_mut().zip(old.strings()) {
            to.clone_from(from);
        }
    }

    /// Gives plural texts `forms` plural forms: forms beyond that are dropped, missing ones repeat the last.
    pub(crate) fn set_forms(&mut self, forms: usize) {
        if let Texts::Plural { forms: texts, .. } = self {
            let last = texts.last().cloned().unwrap_or_default();
            texts.resize(forms, last);
        }
    }
}

/// One text of a catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) context: Option<String>,
    pub(crate) id: MessageId,
    pub(crate) texts: Texts,
    /// Comments of the translators (`# `), kept as they are.
    pub(crate) notes: Vec<String>,
    /// Comments from the source (`#.`, "TRANSLATORS:" comments next to the text).
    pub(crate) comments: Vec<String>,
    pub(crate) fuzzy: bool,
}

impl Entry {
    /// Whether every text of the entry is translated (and the entry is not fuzzy).
    pub(crate) fn translated(&self) -> bool {
        !self.fuzzy && self.texts.complete()
    }
}

/// A whole catalog: the header and the entries in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Catalog {
    /// Translator comments above the header.
    pub(crate) notes: Vec<String>,
    pub(crate) header: Header,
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
    /// A `msgid` that is not spelled like a message id.
    BadId(String),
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
            Syntax::BadId(id) => write!(f, "\"{id}\" is not a message id (lowercase words with dots: area.name)"),
            Syntax::SecondHeader => f.write_str("a second header"),
            Syntax::UnfinishedEntry => f.write_str("entry without msgstr at the end"),
        }
    }
}

impl std::error::Error for SyntaxError {}

impl Catalog {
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
        for (k, v) in self.header.lines() {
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
            keyword(&mut out, "msgid", e.id.as_str());
            match &e.texts {
                Texts::Single(text) => keyword(&mut out, "msgstr", text),
                Texts::Plural { id_plural, forms } => {
                    keyword(&mut out, "msgid_plural", id_plural);
                    for (i, s) in forms.iter().enumerate() {
                        keyword(&mut out, &format!("msgstr[{i}]"), s);
                    }
                }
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

/// An entry while its lines are read: the strings as the file has them, before they are known to be one text or
/// one per plural form (or the header).
#[derive(Default)]
struct Draft {
    context: Option<String>,
    id: String,
    plural: Option<String>,
    strings: Vec<String>,
    notes: Vec<String>,
    comments: Vec<String>,
    fuzzy: bool,
}

#[derive(Default)]
struct Parser {
    catalog: Catalog,
    entry: Draft,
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
        let Draft { context, id, plural, mut strings, notes, comments, fuzzy } = entry;
        let texts = match (plural, strings.len()) {
            (Some(id_plural), _) => Texts::Plural { id_plural, forms: strings },
            (None, 1) => Texts::Single(strings.remove(0)),
            (None, _) => return Err(SyntaxError { line: n, kind: Syntax::PluralStringsWithoutPlural(id) }),
        };
        if id.is_empty() && context.is_none() {
            if self.has_header || !self.catalog.entries.is_empty() {
                return Err(SyntaxError { line: n, kind: Syntax::SecondHeader });
            }
            self.has_header = true;
            self.catalog.notes = notes;
            self.catalog.header = Header::parse(texts.strings().first().map_or("", String::as_str));
            return Ok(());
        }
        let Some(id) = MessageId::parse(&id) else {
            return Err(SyntaxError { line: n, kind: Syntax::BadId(id) });
        };
        self.catalog.entries.push(Entry { context, id, texts, notes, comments, fuzzy });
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
