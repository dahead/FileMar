//! A password as the user typed it ([`Secret`]): kept apart from ordinary text so it is wiped and never printed.

use std::fmt;
use zeroize::Zeroizing;

/// A password: its memory is wiped when it is dropped, and it never shows in `Debug` output (and has no
/// `Display`). Copies the protocol libraries and the system calls make are not covered.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: String) -> Secret {
        Secret(Zeroizing::new(text))
    }

    /// The password typed into `text`; `None` for nothing typed.
    pub fn typed(text: &str) -> Option<Secret> {
        (!text.is_empty()).then(|| Secret::new(text.to_owned()))
    }

    /// The password's text, for the protocol that sends it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}
