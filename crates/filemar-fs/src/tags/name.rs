//! `TagName`: a name a tag can have, checked once where it is typed or read; `TagId`: the identity of a tag.

use std::fmt;

/// A valid tag name: trimmed, not empty, without the separator of the stored value (a comma) or a line break, at
/// most [`TagName::MAX_LEN`] bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TagName(String);

impl TagName {
    /// Longest tag name in bytes.
    pub const MAX_LEN: usize = 255;

    /// The name `text` stands for (surrounding white space dropped), or why it cannot be a tag name.
    pub fn parse(text: &str) -> Result<Self, TagNameError> {
        let name = text.trim();
        if name.is_empty() {
            Err(TagNameError::Empty)
        } else if name.contains([',', '\n', '\r']) {
            Err(TagNameError::Separator)
        } else if name.len() > Self::MAX_LEN {
            Err(TagNameError::TooLong)
        } else {
            Ok(TagName(name.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TagName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a text cannot be a tag name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagNameError {
    Empty,
    /// A comma (the separator of the stored value) or a line break.
    Separator,
    /// Longer than [`TagName::MAX_LEN`] bytes.
    TooLong,
}

impl TagNameError {
    /// The problem in the UI language.
    pub fn message(self) -> &'static str {
        filemar_i18n::t(match self {
            TagNameError::Empty => filemar_i18n::tr_mark!("tags.name_empty"),
            TagNameError::Separator => filemar_i18n::tr_mark!("tags.name_comma"),
            TagNameError::TooLong => filemar_i18n::tr_mark!("tags.name_long"),
        })
    }
}

/// The identity of a tag. Tags have no identity but their name (the files store only names), so this is the name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TagId(TagName);

impl TagId {
    pub fn name(&self) -> &TagName {
        &self.0
    }
}

impl From<TagName> for TagId {
    fn from(name: TagName) -> Self {
        TagId(name)
    }
}

impl fmt::Display for TagId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
