//! `Search`: what the user looks for on the pinboard, a text, the color of a pin or both.

use super::note::Note;
use super::office::Office;
use super::project::Project;
use super::sticky_note::StickyNote;
use super::task::Task;
use filemar_fs::tags::TagId;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    text: String,
    pin: Option<TagId>,
}

impl Search {
    /// Whether anything is looked for.
    pub fn is_on(&self) -> bool {
        !self.text.is_empty() || self.pin.is_some()
    }

    /// The text looked for, as typed.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The pin whose sheets are looked for.
    pub fn pin(&self) -> Option<&TagId> {
        self.pin.as_ref()
    }

    /// Adds typed text; white space cannot start a search. Returns whether it was taken.
    pub fn type_text(&mut self, typed: &str) -> bool {
        if self.text.is_empty() && typed.trim().is_empty() {
            return false;
        }
        self.text.push_str(typed);
        true
    }

    /// Takes back the last letter; returns whether there was one.
    pub fn erase(&mut self) -> bool {
        self.text.pop().is_some()
    }

    /// Looks for the sheets with this pin, or for those of any if it was looked for already.
    pub fn switch_pin(&mut self, pin: TagId) {
        self.pin = if self.pin.as_ref() == Some(&pin) { None } else { Some(pin) };
    }

    /// Whether `task` is among what is looked for (everything is, without a search): by a pin that colors it, and by
    /// its title, its notes or the name of its project.
    pub fn finds_task(&self, office: &Office, task: &Task) -> bool {
        let project = task.project().and_then(|id| office.project(id));
        let title = task.title.iter().map(|title| title.as_str());
        let texts = title.chain(task.notes.iter().map(Note::as_str)).chain(project.map(|p| p.name.as_str()));
        self.pin.as_ref().is_none_or(|pin| office.colors_of(task).contains(pin)) && self.finds_text(texts)
    }

    /// Whether `project` is among what is looked for: by a pin of it, and by its name and its notes.
    pub fn finds_project(&self, project: &Project) -> bool {
        let texts = std::iter::once(project.name.as_str()).chain(project.notes.iter().map(Note::as_str));
        self.pin.as_ref().is_none_or(|pin| project.tags.contains(pin)) && self.finds_text(texts)
    }

    /// Whether `note` is among what is looked for. It has no pins.
    pub fn finds_note(&self, note: &StickyNote) -> bool {
        self.pin.is_none() && self.finds_text(std::iter::once(note.text.as_str()))
    }

    fn finds_text<'a>(&self, mut texts: impl Iterator<Item = &'a str>) -> bool {
        let wanted = self.text.trim_end().to_lowercase();
        wanted.is_empty() || texts.any(|text| text.to_lowercase().contains(&wanted))
    }
}
