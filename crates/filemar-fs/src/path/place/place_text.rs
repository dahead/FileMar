//! A place together with the text it was read from: the form the code that still passes places as paths (tabs,
//! lists, history, the platform's folder readers) keeps, until it holds a [`Place`] itself.

use super::kind::PlaceKind;
use super::local::LocalPath;
use super::rules::PlaceRules;
use super::value::Place;
use std::path::{Path, PathBuf};

/// The text exactly as it came (a server's subfolder joined on Windows keeps its `\`), so [`PlaceText::path`] gives
/// back what was read, and the place it names: none for an empty text, a server address that does not parse or a
/// saved search written by its name (as before saved searches had ids).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceText {
    text: PathBuf,
    place: Option<Place>,
}

impl From<Place> for PlaceText {
    fn from(place: Place) -> Self {
        PlaceText { text: place.to_path(), place: Some(place) }
    }
}

impl AsRef<Path> for PlaceText {
    fn as_ref(&self) -> &Path {
        &self.text
    }
}

impl PlaceText {
    /// The place `path` names. No I/O.
    pub fn parse(path: impl Into<PathBuf>, rules: &dyn PlaceRules) -> PlaceText {
        let text = path.into();
        let place = Place::from_path(&text, rules).ok();
        PlaceText { text, place }
    }

    /// The same text read again: an archive may have turned out to be a real folder since `rules` learned more
    /// folders.
    pub fn reparse(self, rules: &dyn PlaceRules) -> PlaceText {
        PlaceText::parse(self.text, rules)
    }

    /// The text, exactly as read.
    pub fn path(&self) -> &Path {
        &self.text
    }

    pub fn into_path(self) -> PathBuf {
        self.text
    }

    /// The place the text names, if any.
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    pub fn kind(&self) -> PlaceKind {
        PlaceKind::of_place(self.place.as_ref())
    }

    /// [`Place::local_folder`].
    pub fn local_folder(&self) -> Option<&LocalPath> {
        self.place.as_ref()?.local_folder()
    }

    /// [`Place::shell_folder`].
    pub fn shell_folder(&self) -> Option<LocalPath> {
        self.place.as_ref()?.shell_folder()
    }

    /// [`Place::parent`] as text.
    pub fn parent(&self, drives_in_this_pc: bool) -> Option<PathBuf> {
        self.place.as_ref()?.parent(drives_in_this_pc).map(|p| p.to_path())
    }
}

impl Place {
    /// [`Place::parent`] of the place a text names, as text.
    pub fn parent_of(path: &Path, drives_in_this_pc: bool, rules: &dyn PlaceRules) -> Option<PathBuf> {
        Place::from_path(path, rules).ok()?.parent(drives_in_this_pc).map(|p| p.to_path())
    }
}
