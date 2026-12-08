//! The key of a text: the message id the source names it by.

use std::fmt;

/// A message id: lowercase words (`a-z`, digits, `_`) joined by dots, at least two (`area.name`, e.g.
/// `cmd.copy_path`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct MessageId(String);

impl MessageId {
    /// `text` as a message id; `None` when it is not spelled like one.
    pub(crate) fn parse(text: &str) -> Option<MessageId> {
        let word =
            |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        (text.contains('.') && text.split('.').all(word)).then(|| MessageId(text.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MessageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
