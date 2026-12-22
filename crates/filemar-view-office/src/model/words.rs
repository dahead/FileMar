//! The words of a name or title ([`Words`]), by which files are found to belong together.

use std::hash::{Hash, Hasher};

/// A word; it is the same in capital and small letters.
#[derive(Clone, Debug)]
pub struct Word {
    written: String,
    lower: String,
}

impl PartialEq for Word {
    fn eq(&self, other: &Word) -> bool {
        self.lower == other.lower
    }
}

impl Eq for Word {}

impl Hash for Word {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.lower.hash(state);
    }
}

impl Word {
    /// `text` as one word; `None` where it says nothing: it is short, or a number that only counts (a version, a
    /// date). A year says something.
    pub fn parse(text: &str) -> Option<Word> {
        const SHORTEST: usize = 3;
        const YEAR_DIGITS: usize = 4;
        let is_number = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
        let lower = text.to_lowercase();
        let is_one = lower.chars().all(char::is_alphanumeric);
        let is_version = lower.strip_prefix('v').is_some_and(is_number);
        let counts = is_number(&lower) && lower.len() != YEAR_DIGITS;
        let says_something = is_one && lower.chars().count() >= SHORTEST && !is_version && !counts;
        says_something.then(|| Word { written: text.to_owned(), lower })
    }

    /// As it was written where it was found.
    pub fn as_str(&self) -> &str {
        &self.written
    }

    /// Whether it may name what several files are about.
    pub(super) fn is_telling(&self) -> bool {
        const SHORTEST: usize = 4;
        self.lower.chars().count() >= SHORTEST && self.lower.chars().all(char::is_alphabetic)
    }

    /// Whether `other` is this word or a longer one that starts with it.
    fn begins(&self, other: &Word) -> bool {
        const SHORTEST: usize = 4;
        self == other || self.lower.chars().count() >= SHORTEST && other.lower.starts_with(&self.lower)
    }
}

/// The words of a text that say something, each once.
#[derive(Clone, Debug, Default)]
pub struct Words(Vec<Word>);

impl Words {
    pub fn of(text: &str) -> Words {
        Words::default().and(text)
    }

    /// These words and those of `text`.
    pub fn and(mut self, text: &str) -> Words {
        for word in text.split(|c: char| !c.is_alphanumeric()).filter_map(Word::parse) {
            if !self.0.contains(&word) {
                self.0.push(word);
            }
        }
        self
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Word> {
        self.0.iter()
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// Whether `other` has every one of these words, or longer ones that start with them. No words are in nothing.
    pub fn are_in(&self, other: &Words) -> bool {
        !self.0.is_empty() && self.0.iter().all(|word| other.0.iter().any(|longer| word.begins(longer)))
    }

    /// Whether both have the same words, in any order.
    pub fn are_those_of(&self, other: &Words) -> bool {
        !self.0.is_empty() && self.count() == other.count() && self.0.iter().all(|word| other.0.contains(word))
    }
}
