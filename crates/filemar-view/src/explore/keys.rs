//! The keys of a view steered by actions: the set of a view's actions ([`ExploreAction`]), the key bound to each
//! ([`KeyBindings`], stored in the view's settings as one key name per action), the actions held down
//! ([`ActionSet`]), and the rows that choose the keys on the settings' Keyboard shortcuts page.

use crate::settings_rows::{SettingsRows, choice_among};
use filemar_core::keys::{BINDABLE, Key};
use filemar_core::view_sections::ViewSections;
use serde::de::Deserializer;
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// The actions of a view that keys are bound to.
pub trait ExploreAction: Copy + PartialEq + 'static {
    /// Every action, in the order the settings show and store them.
    const ALL: &'static [Self];

    /// The action's name in the settings file.
    fn stored_name(self) -> &'static str;

    /// The key the action has until the user chooses another.
    fn default_key(self) -> Key;

    /// Whether the action lasts while its key is held instead of happening once per press.
    fn held(self) -> bool;

    /// The action a fixed key does when no action is bound to it (the arrow keys, which the settings never offer).
    fn of_fixed(key: Key) -> Option<Self>;

    /// The action's place in [`ExploreAction::ALL`].
    fn slot(self) -> usize {
        Self::ALL.iter().position(|&a| a == self).unwrap_or_default()
    }
}

/// The key of every action of a view.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyBindings<A> {
    /// By the action's place in [`ExploreAction::ALL`].
    keys: Vec<Key>,
    action: PhantomData<A>,
}

impl<A: ExploreAction> Default for KeyBindings<A> {
    fn default() -> Self {
        Self { keys: A::ALL.iter().map(|a| a.default_key()).collect(), action: PhantomData }
    }
}

impl<A: ExploreAction> KeyBindings<A> {
    pub fn get(&self, action: A) -> Key {
        self.keys[action.slot()]
    }

    pub fn set(&mut self, action: A, key: Key) {
        self.keys[action.slot()] = key;
    }

    /// The action `key` does: the first one bound to it, else a fixed key's own.
    pub fn action(&self, key: Key) -> Option<A> {
        A::ALL.iter().copied().find(|&a| self.get(a) == key).or_else(|| A::of_fixed(key))
    }

    /// Every key that does `action`: the one bound to it (unless an earlier action has the same key), then the
    /// fixed ones no binding takes.
    pub fn keys_of(&self, action: A) -> impl Iterator<Item = Key> + '_ {
        let bound = self.get(action);
        let fixed = Key::ALL.iter().copied().filter(move |&k| k != bound);
        std::iter::once(bound).chain(fixed).filter(move |&k| self.action(k) == Some(action))
    }

    /// A row per action that chooses its key among the bindable ones; `label` names an action, `set` stores a
    /// chosen key in the view's settings.
    pub fn rows(&self, rows: &mut dyn SettingsRows, label: fn(A) -> &'static str, set: fn(&mut ViewSections, A, Key)) {
        let keys: Vec<(Option<Key>, &str)> = BINDABLE.iter().map(|&k| (Some(k), k.label())).collect();
        for &a in A::ALL {
            // A key the page does not offer (a hand-written settings file) shows as no choice.
            let current = Some(self.get(a)).filter(|k| BINDABLE.contains(k));
            choice_among(rows, label(a), "", current, &keys, move |s, v| {
                if let Some(key) = v {
                    set(s, a, key);
                }
            });
        }
    }
}

/// Stored as a table of the actions' names with the toolkit's key names (`forward = "w"`).
impl<A: ExploreAction> Serialize for KeyBindings<A> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(A::ALL.len()))?;
        for &a in A::ALL {
            map.serialize_entry(a.stored_name(), self.get(a).name())?;
        }
        map.end()
    }
}

/// An action that is missing or names no key keeps its default key.
impl<'de, A: ExploreAction> Deserialize<'de> for KeyBindings<A> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stored = BTreeMap::<String, String>::deserialize(deserializer)?;
        let mut keys = Self::default();
        for &a in A::ALL {
            let key = stored.get(a.stored_name()).and_then(|name| Key::from_name(&name.to_ascii_lowercase()));
            if let Some(key) = key {
                keys.set(a, key);
            }
        }
        Ok(keys)
    }
}

/// A set of a view's actions: the ones whose keys are held down.
#[derive(Debug, PartialEq, Eq)]
pub struct ActionSet<A> {
    /// A bit per action, by its place in [`ExploreAction::ALL`].
    bits: u64,
    action: PhantomData<A>,
}

impl<A> Clone for ActionSet<A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A> Copy for ActionSet<A> {}

impl<A> Default for ActionSet<A> {
    fn default() -> Self {
        Self { bits: 0, action: PhantomData }
    }
}

impl<A: ExploreAction> ActionSet<A> {
    fn bit(action: A) -> u64 {
        1u64.checked_shl(action.slot() as u32).unwrap_or(0)
    }

    pub fn insert(&mut self, action: A) {
        self.bits |= Self::bit(action);
    }

    pub fn remove(&mut self, action: A) {
        self.bits &= !Self::bit(action);
    }

    pub fn contains(&self, action: A) -> bool {
        self.bits & Self::bit(action) != 0
    }

    pub fn is_empty(&self) -> bool {
        self.bits == 0
    }

    pub fn clear(&mut self) {
        self.bits = 0;
    }
}
