//! The views' own sections of the settings and of a folder's look: view id -> a table only that view reads and
//! changes. Core stores them without knowing their types; a view reads its section typed with
//! [`ViewSections::get`], parsed once per change, so paint code pays a lookup and a downcast.

use crate::kinds::ViewId;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::any::Any;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

/// What a view keeps in its section: its fields read with `#[serde(default)]`, so a missing value has its default.
/// Every such type is one (blanket impl); the view id is the caller's.
pub trait ViewSection: Default + Clone + PartialEq + Serialize + DeserializeOwned + Send + Sync + 'static {}

impl<T: Default + Clone + PartialEq + Serialize + DeserializeOwned + Send + Sync + 'static> ViewSection for T {}

type Typed = Arc<dyn Any + Send + Sync>;

/// A view's section as a typed handle: a view names it once (`const PREFS: Section<TimelinePrefs> =
/// Section::new(ID)`) and reads and changes it through it.
pub struct Section<T> {
    view: ViewId,
    of: PhantomData<fn() -> T>,
}

impl<T> Clone for Section<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Section<T> {}

impl<T: ViewSection> Section<T> {
    pub const fn new(view: ViewId) -> Self {
        Section { view, of: PhantomData }
    }

    /// See [`ViewSections::get`].
    pub fn get(self, sections: &ViewSections) -> Arc<T> {
        sections.get(self.view)
    }

    /// See [`ViewSections::change`].
    pub fn change(self, sections: &mut ViewSections, change: impl FnOnce(&mut T)) -> bool {
        sections.change(self.view, change)
    }
}

/// The sections by view id. Equality, cloning and the stored form are the tables'; the parsed values are a cache.
#[derive(Default)]
pub struct ViewSections {
    /// The stored form: by the view id's text, as sections of views this version does not have are kept too.
    raw: BTreeMap<String, toml::Table>,
    /// The sections read so far (a handful): `get` fills it behind `&self`, so it is behind a lock.
    typed: Mutex<Vec<(ViewId, Typed)>>,
}

impl ViewSections {
    /// The section of `view` as `T`; a missing section, or one `T` cannot read (another version wrote it), is
    /// `T::default()`.
    pub fn get<T: ViewSection>(&self, view: ViewId) -> Arc<T> {
        let mut typed = self.typed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(value) = typed.iter().find(|(v, _)| *v == view).and_then(|(_, t)| t.clone().downcast::<T>().ok()) {
            return value;
        }
        let value = Arc::new(self.parse::<T>(view));
        typed.retain(|(v, _)| *v != view);
        typed.push((view, value.clone()));
        value
    }

    /// Changes the section of `view`; false when `change` left it as it was. A section back at its defaults is left
    /// out of the stored form.
    pub fn change<T: ViewSection>(&mut self, view: ViewId, change: impl FnOnce(&mut T)) -> bool {
        let before = self.get::<T>(view);
        let mut after = T::clone(&before);
        change(&mut after);
        if after == *before {
            return false;
        }
        if after == T::default() {
            self.raw.remove(view.as_str());
        } else if let Ok(table) = toml::Table::try_from(&after) {
            self.raw.insert(view.as_str().to_owned(), table);
        }
        let typed = self.typed.get_mut().unwrap_or_else(PoisonError::into_inner);
        typed.retain(|(v, _)| *v != view);
        typed.push((view, Arc::new(after)));
        true
    }

    /// Drops the section of `view`; false when it had none.
    pub fn remove(&mut self, view: ViewId) -> bool {
        self.typed.get_mut().unwrap_or_else(PoisonError::into_inner).retain(|(v, _)| *v != view);
        self.raw.remove(view.as_str()).is_some()
    }

    fn parse<T: ViewSection>(&self, view: ViewId) -> T {
        self.raw.get(view.as_str()).and_then(|t| toml::Value::Table(t.clone()).try_into().ok()).unwrap_or_default()
    }

    /// Whether no view has a section (left out of the stored form then).
    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }
}

impl Clone for ViewSections {
    fn clone(&self) -> Self {
        let typed = self.typed.lock().unwrap_or_else(PoisonError::into_inner).clone();
        ViewSections { raw: self.raw.clone(), typed: Mutex::new(typed) }
    }
}

impl PartialEq for ViewSections {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl std::fmt::Debug for ViewSections {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.raw.fmt(f)
    }
}

impl Serialize for ViewSections {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.raw.serialize(s)
    }
}

impl<'de> Deserialize<'de> for ViewSections {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(ViewSections { raw: BTreeMap::deserialize(d)?, typed: Mutex::default() })
    }
}
