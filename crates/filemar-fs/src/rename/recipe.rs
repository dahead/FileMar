//! What a batch rename does to every name: a [`RenameRecipe`] of replacement rules applied in order, a name pattern,
//! a counter and a case change. A recipe is also what a preset stores (TOML, every field optional, unknown keys
//! refused so another file is not taken for a preset).

use filemar_i18n::{Choice, tr_mark};
use regex::{NoExpand, Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

/// Which part of a name a rule or the case change works on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    /// The name without its extension.
    #[default]
    #[serde(rename = "name")]
    NameOnly,
    #[serde(rename = "extension")]
    ExtensionOnly,
    #[serde(rename = "both")]
    NameAndExtension,
}

impl Choice for Scope {
    const ALL: &'static [Self] = &[Scope::NameOnly, Scope::ExtensionOnly, Scope::NameAndExtension];

    fn label(self) -> &'static str {
        match self {
            Scope::NameOnly => tr_mark!("common.name"),
            Scope::ExtensionOnly => tr_mark!("common.extension"),
            Scope::NameAndExtension => tr_mark!("rename.name_extension"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseChange {
    #[default]
    Unchanged,
    Lower,
    Upper,
    Title,
}

impl Choice for CaseChange {
    const ALL: &'static [Self] = &[CaseChange::Unchanged, CaseChange::Lower, CaseChange::Upper, CaseChange::Title];

    fn label(self) -> &'static str {
        match self {
            CaseChange::Unchanged => tr_mark!("rename.unchanged"),
            CaseChange::Lower => tr_mark!("rename.lowercase"),
            CaseChange::Upper => tr_mark!("rename.uppercase"),
            CaseChange::Title => tr_mark!("rename.title_case"),
        }
    }
}

impl CaseChange {
    /// `s` in this case.
    pub fn apply(self, s: &str) -> String {
        match self {
            CaseChange::Unchanged => s.to_owned(),
            CaseChange::Lower => s.to_lowercase(),
            CaseChange::Upper => s.to_uppercase(),
            CaseChange::Title => {
                let mut out = String::with_capacity(s.len());
                let mut word_start = true;
                for c in s.chars() {
                    if word_start && c.is_alphabetic() {
                        out.extend(c.to_uppercase());
                    } else {
                        out.extend(c.to_lowercase());
                    }
                    word_start = !c.is_alphanumeric() && c != '\'';
                }
                out
            }
        }
    }
}

/// The case change and the part of the name it applies to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CaseRule {
    pub change: CaseChange,
    pub scope: Scope,
}

/// How a rule's search text is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    /// As it is.
    #[default]
    Text,
    /// As a regular expression; the replacement may use `$1`, `${name}`.
    Regex,
}

/// One search and replace of a recipe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Replacement {
    /// A switched-off rule keeps its texts but does nothing.
    pub enabled: bool,
    pub search: String,
    pub replace: String,
    pub mode: SearchMode,
    pub match_case: bool,
    /// Replace every match, not only the first.
    pub replace_all: bool,
    pub scope: Scope,
}

impl Default for Replacement {
    fn default() -> Self {
        Self {
            enabled: true,
            search: String::new(),
            replace: String::new(),
            mode: SearchMode::Text,
            match_case: false,
            replace_all: true,
            scope: Scope::NameOnly,
        }
    }
}

/// A search text that is no valid regular expression, and why.
#[derive(Clone, Debug)]
pub struct RegexError(regex::Error);

impl std::fmt::Display for RegexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for RegexError {}

impl Replacement {
    /// The rule ready to run; `None` while it does nothing (switched off or no search text).
    pub fn compile(&self) -> Result<Option<CompiledReplacement<'_>>, RegexError> {
        if !self.enabled || self.search.is_empty() {
            return Ok(None);
        }
        let source = match self.mode {
            SearchMode::Text => regex::escape(&self.search),
            SearchMode::Regex => self.search.clone(),
        };
        let regex = RegexBuilder::new(&source).case_insensitive(!self.match_case).build().map_err(RegexError)?;
        Ok(Some(CompiledReplacement { rule: self, regex }))
    }
}

/// A rule with its search text compiled.
pub struct CompiledReplacement<'a> {
    rule: &'a Replacement,
    regex: Regex,
}

impl CompiledReplacement<'_> {
    pub fn scope(&self) -> Scope {
        self.rule.scope
    }

    /// `text` with the matches replaced.
    pub fn apply(&self, text: &str) -> String {
        let limit = if self.rule.replace_all { 0 } else { 1 };
        match self.rule.mode {
            SearchMode::Regex => self.regex.replacen(text, limit, self.rule.replace.as_str()).into_owned(),
            SearchMode::Text => self.regex.replacen(text, limit, NoExpand(&self.rule.replace)).into_owned(),
        }
    }
}

/// How many digits the counter `{n}` has at least (zero-padded): 1 to 10.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Digits(u8);

impl Digits {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 10;

    /// `digits` when it is 1 to 10.
    pub fn new(digits: u8) -> Option<Digits> {
        (Self::MIN..=Self::MAX).contains(&digits).then_some(Digits(digits))
    }

    pub fn get(self) -> u8 {
        self.0
    }

    pub(super) fn width(self) -> usize {
        usize::from(self.0)
    }
}

impl Default for Digits {
    fn default() -> Self {
        Digits(1)
    }
}

impl TryFrom<u8> for Digits {
    type Error = String;

    fn try_from(digits: u8) -> Result<Self, Self::Error> {
        Digits::new(digits).ok_or_else(|| format!("digits must be {} to {}", Digits::MIN, Digits::MAX))
    }
}

impl From<Digits> for u8 {
    fn from(digits: Digits) -> u8 {
        digits.0
    }
}

/// The counter `{n}`: its first number and its least number of digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Counter {
    pub start: u32,
    pub digits: Digits,
}

impl Default for Counter {
    fn default() -> Self {
        Self { start: 1, digits: Digits::default() }
    }
}

/// Everything a batch rename does to a name, in this order: the replacements one after the other, the pattern, the
/// case change, then the clean-up of characters the platform does not allow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenameRecipe {
    pub replacements: Vec<Replacement>,
    /// The new name without its extension. Tokens: `{name}` (the name after the replacements), `{n}` (counter),
    /// `{date}` (modified, local), `{today}`.
    pub pattern: String,
    pub counter: Counter,
    pub case: CaseRule,
}

impl Default for RenameRecipe {
    fn default() -> Self {
        Self {
            replacements: vec![Replacement::default()],
            pattern: "{name}".into(),
            counter: Counter::default(),
            case: CaseRule::default(),
        }
    }
}
