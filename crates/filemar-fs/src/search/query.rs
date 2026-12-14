//! What the full-text search looks for: one text or several, a file matches if a line contains any of them.
//!
//! Typed plainly, the whole text is searched, `;` included (`a;b` finds "a;b"). Several texts are each put in
//! double quotes and separated by `;` (`"error 1";"warning 2"`, a `;` at the end is allowed); a `;` inside the
//! quotes belongs to the text. A text that does not consist of quoted texts only (`say "hi"`) is searched as typed.

/// The texts of a content search, read once from what the user typed.
#[derive(Clone, PartialEq, Eq)]
pub struct ContentQuery {
    /// The text as typed, without surrounding spaces (to offer it again).
    text: String,
    /// The texts searched, lowercase, at least one, none empty.
    texts: Vec<String>,
}

impl ContentQuery {
    /// `None` when `text` holds nothing to search.
    pub fn new(text: &str) -> Option<Self> {
        let typed = text.trim();
        let texts = match quoted(typed) {
            Some(texts) => texts.into_iter().filter(|t| !t.is_empty()).map(str::to_lowercase).collect(),
            None if typed.is_empty() => Vec::new(),
            None => vec![typed.to_lowercase()],
        };
        (!texts.is_empty()).then(|| ContentQuery { text: typed.to_owned(), texts })
    }

    /// The text as typed.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The texts searched, lowercase.
    pub(crate) fn texts(&self) -> &[String] {
        &self.texts
    }
}

/// The texts of `typed` if it consists of quoted texts separated by `;` (spaces around them and a final `;` allowed).
fn quoted(typed: &str) -> Option<Vec<&str>> {
    let mut texts = Vec::new();
    let mut rest = typed;
    while !rest.is_empty() {
        let inner = rest.strip_prefix('"')?;
        let end = inner.find('"')?;
        texts.push(&inner[..end]);
        rest = inner[end + 1..].trim_start();
        if !rest.is_empty() {
            rest = rest.strip_prefix(';')?.trim_start();
        }
    }
    (!texts.is_empty()).then_some(texts)
}

impl std::fmt::Debug for ContentQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ContentQuery").field(&self.text).finish()
    }
}

/// Stored as the text typed; a text with nothing to search reads as no query.
pub(crate) mod optional_text {
    use super::ContentQuery;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(query: &Option<ContentQuery>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(query.as_ref().map_or("", ContentQuery::text))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ContentQuery>, D::Error> {
        Ok(ContentQuery::new(&String::deserialize(d)?))
    }
}
