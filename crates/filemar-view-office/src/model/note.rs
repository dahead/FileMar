//! `Note`: a written text; `Notes`: the separate notes of a task or project.

use std::fmt;

/// A text of one or more lines, not empty, without white space around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Note(String);

impl Note {
    /// The note `text` stands for; `None` when it holds nothing but white space.
    pub fn parse(text: &str) -> Option<Note> {
        let text = text.trim();
        (!text.is_empty()).then(|| Note(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Any number of notes in the order they stand on the sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes(Vec<Note>);

impl Notes {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Note> {
        self.0.iter()
    }

    /// Adds `note` at `position`, or at the end where there are fewer notes.
    pub fn insert(&mut self, position: usize, note: Note) {
        self.0.insert(position.min(self.0.len()), note);
    }

    pub fn push(&mut self, note: Note) {
        self.0.push(note);
    }

    /// Adds the notes of `others` at the end.
    pub(super) fn append(&mut self, others: Notes) {
        self.0.extend(others.0);
    }

    /// Puts `note` in place of the one at `position`; `None` (its text was cleared) takes that one away. Returns the
    /// note that stood there, `None` where there is none and nothing changes.
    pub fn rewrite(&mut self, position: usize, note: Option<Note>) -> Option<Note> {
        let old = self.0.get_mut(position)?;
        Some(match note {
            Some(note) => std::mem::replace(old, note),
            None => self.0.remove(position),
        })
    }
}
