//! The ids of windows and tab groups: unique across runs, kept in the session and sent between processes. Each is
//! its own type so a group id cannot be passed where a window id is meant; on disk both stay plain strings.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Defines an id type over a 32-character hex string ([`filemar_fs::ids::new_id`]).
macro_rules! string_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// A new id, unique within and across runs.
            pub fn new() -> Self {
                Self(filemar_fs::ids::new_id())
            }

            /// No id (a record read from an old or broken session, or a stand-in where none applies).
            pub const fn empty() -> Self {
                Self(String::new())
            }

            /// No id yet: a record read from an old or broken session.
            pub fn is_empty(&self) -> bool {
                self.0.is_empty()
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl From<String> for $name {
            /// An id read back as text (a window address another process sent).
            fn from(text: String) -> Self {
                Self(text)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

string_id!(
    /// A window's id in the session.
    WindowId
);

string_id!(
    /// A tab group's id, unique across all windows.
    GroupId
);

#[cfg(test)]
mod tests {
    use super::*;

    /// The session file keeps ids as plain strings, as before they had their own types.
    #[test]
    fn ids_are_plain_strings_on_disk() {
        let id = GroupId::from("abc".to_owned());
        assert_eq!(serde_json::to_string(&id).ok().as_deref(), Some("\"abc\""));
        let back: Option<WindowId> = serde_json::from_str("\"xyz\"").ok();
        assert_eq!(back.as_ref().map(WindowId::as_str), Some("xyz"));
    }
}
