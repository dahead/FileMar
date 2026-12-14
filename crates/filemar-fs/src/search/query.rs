//! What the full-text search looks for: alternatives of texts, a file matches if it contains every text of one
//! alternative (anywhere in the file, not necessarily on one line).
//!
//! Typed plainly, the whole text is searched, `;` and spaces included (`a;b` finds "a;b"). Texts in double quotes
//! side by side must all be in the file (`"invoice" "2025"`); `;` separates alternatives (`"error";"warning"` finds
//! either) and binds weaker (`"a" "b";"c"`: a and b, or c); a final `;` is allowed. A `;` or space inside the quotes
//! belongs to the text. A text that does not consist of quoted texts only (`say "hi"`) is searched as typed.

/// The alternatives of a content search, read once from what the user typed.
#[derive(Clone, PartialEq, Eq)]
pub struct ContentQuery {
    /// The text as typed, without surrounding spaces (to offer it again).
    text: String,
    /// At least one.
    alternatives: Vec<AllOf>,
}

/// Texts a file must all contain (lowercase, at least one, none empty).
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct AllOf(Vec<String>);

impl AllOf {
    pub(crate) fn texts(&self) -> &[String] {
        &self.0
    }
}

impl ContentQuery {
    /// `None` when `text` holds nothing to search.
    pub fn new(text: &str) -> Option<Self> {
        let typed = text.trim();
        let alternatives: Vec<AllOf> = match quoted(typed) {
            Some(alternatives) => alternatives
                .into_iter()
                .map(|texts| AllOf(texts.into_iter().filter(|t| !t.is_empty()).map(str::to_lowercase).collect()))
                .filter(|all| !all.0.is_empty())
                .collect(),
            None if typed.is_empty() => Vec::new(),
            None => vec![AllOf(vec![typed.to_lowercase()])],
        };
        (!alternatives.is_empty()).then(|| ContentQuery { text: typed.to_owned(), alternatives })
    }

    /// The text as typed.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn alternatives(&self) -> &[AllOf] {
        &self.alternatives
    }
}

/// The alternatives of `typed` if it consists of quoted texts only: side by side (spaces between them optional) in
/// one alternative, separated by `;` into several.
fn quoted(typed: &str) -> Option<Vec<Vec<&str>>> {
    let mut alternatives = vec![Vec::new()];
    let mut rest = typed;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix(';') {
            alternatives.push(Vec::new());
            rest = after.trim_start();
            continue;
        }
        let inner = rest.strip_prefix('"')?;
        let end = inner.find('"')?;
        alternatives.last_mut()?.push(&inner[..end]);
        rest = inner[end + 1..].trim_start();
    }
    alternatives.iter().any(|texts| !texts.is_empty()).then_some(alternatives)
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
