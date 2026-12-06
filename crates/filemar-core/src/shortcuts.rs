//! The user's changed shortcuts as the settings keep them: which command ([`CommandId`]) gets which keys
//! ([`Binding`]). Core knows the commands only by their ids; the app's command table and the views name their commands
//! with them, so a shortcut stored for a command this version does not have is kept as it is.

use crate::keys::KeyboardShortcut;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// A command's stable id in the settings file: a name (`NewTab`, `FsnPrune`), with the command's argument in
/// parentheses where it has one (`SwitchTab(3)`, `View(details)`, `Zoom(true)`). Ordered by its text, so the settings
/// file lists the shortcuts as it always did.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandId(Cow<'static, str>);

impl CommandId {
    /// The id as the settings file writes it (`NewTab`, `FsnMatch(true)`), for a command that names its id once as a
    /// constant.
    pub const fn new(text: &'static str) -> CommandId {
        CommandId(Cow::Borrowed(text))
    }

    /// The id of the command `name` with `argument`: `name(argument)`.
    pub fn with_argument(name: &'static str, argument: impl fmt::Display) -> CommandId {
        CommandId(Cow::Owned(format!("{name}({argument})")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A text that is no command id: empty, a name with other than letters and digits, or an argument that is empty,
/// unclosed or followed by more text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotACommandId;

impl fmt::Display for NotACommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a command id")
    }
}

impl FromStr for CommandId {
    type Err = NotACommandId;

    fn from_str(text: &str) -> Result<CommandId, NotACommandId> {
        let (name, argument) = match text.split_once('(') {
            Some((name, rest)) => (name, Some(rest.strip_suffix(')').ok_or(NotACommandId)?)),
            None => (text, None),
        };
        let name_ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric());
        let argument_ok = argument.is_none_or(|a| !a.is_empty() && !a.contains(['(', ')']));
        if name_ok && argument_ok { Ok(CommandId(Cow::Owned(text.to_owned()))) } else { Err(NotACommandId) }
    }
}

impl Serialize for CommandId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for CommandId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<CommandId, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

/// The keys the user gave a command instead of its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    /// No shortcut (stored as `""`).
    None,
    /// These keys (stored in the toolkit's keystroke notation, "ctrl-shift-t").
    Keys(KeyboardShortcut),
}

impl Binding {
    /// The shortcut it gives, if any.
    pub fn shortcut(self) -> Option<KeyboardShortcut> {
        match self {
            Binding::None => None,
            Binding::Keys(shortcut) => Some(shortcut),
        }
    }

    /// The binding that gives `shortcut` (`None`: no shortcut).
    pub fn of(shortcut: Option<KeyboardShortcut>) -> Binding {
        shortcut.map_or(Binding::None, Binding::Keys)
    }
}

impl Serialize for Binding {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Binding::None => s.serialize_str(""),
            Binding::Keys(shortcut) => s.serialize_str(&shortcut.notation()),
        }
    }
}

impl<'de> Deserialize<'de> for Binding {
    /// Keys this version does not know are an error: the settings leave that one entry out and name it, and the
    /// command keeps its default.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Binding, D::Error> {
        let text = String::deserialize(d)?;
        if text.is_empty() {
            return Ok(Binding::None);
        }
        KeyboardShortcut::parse(&text)
            .map(Binding::Keys)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown keys \"{text}\"")))
    }
}

/// The changed shortcuts by command; every other command keeps its default.
pub type Shortcuts = BTreeMap<CommandId, Binding>;
