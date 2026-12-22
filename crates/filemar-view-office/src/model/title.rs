//! `Title`: the title of a task or the name of a project.

use std::fmt;

/// One line of text, not empty, without white space around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Title(String);

impl Title {
    /// The title `text` stands for, line breaks and repeated white space made single spaces; `None` when nothing is
    /// left.
    pub fn parse(text: &str) -> Option<Title> {
        let title = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!title.is_empty()).then_some(Title(title))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Title {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
