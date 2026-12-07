//! Saved tab sessions: a window's tabs kept under a name, to be opened again later.

use super::tabs::TabStrip;
use filemar_fs::time::{self, Timestamp};
use serde::{Deserialize, Serialize};

filemar_fs::serial_type!(
    /// A saved tab session while the app runs (not stored: made when the session file is read).
    pub TabSessionId
);

/// A saved tab session's name. Two names are the same when they differ only in case; the file keeps the name as
/// written.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionName(String);

impl SessionName {
    /// A name from user input: trimmed, `None` when nothing is left.
    pub fn parse(text: &str) -> Option<SessionName> {
        let text = text.trim();
        (!text.is_empty()).then(|| SessionName(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn key(&self) -> impl Iterator<Item = char> + '_ {
        self.0.chars().flat_map(char::to_lowercase)
    }
}

impl PartialEq for SessionName {
    fn eq(&self, other: &Self) -> bool {
        self.key().eq(other.key())
    }
}

impl Eq for SessionName {}

impl std::fmt::Display for SessionName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTabSession {
    #[serde(skip, default = "TabSessionId::new")]
    pub id: TabSessionId,
    pub name: SessionName,
    #[serde(flatten)]
    pub strip: TabStrip,
    /// When the tabs were saved; unknown when the file does not say.
    #[serde(with = "time::zero_unknown")]
    pub saved: Option<Timestamp>,
}

impl Default for SavedTabSession {
    /// No tabs, with a new id.
    fn default() -> Self {
        Self { id: TabSessionId::new(), name: SessionName::default(), strip: TabStrip::default(), saved: None }
    }
}
