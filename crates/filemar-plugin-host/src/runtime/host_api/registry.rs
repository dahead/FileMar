//! The ids a plugin registered, with what depends on what (menu entries and buttons run a command, buttons sit in
//! a toolbar) and the untranslated contributions, so they can be sent again when the language changes.

use crate::protocol::{Contribution, Setting};
use std::collections::HashMap;

struct Entry {
    /// The command and toolbar the contribution needs.
    parents: Vec<String>,
    /// As registered (untranslated); `None` for icons, which have no texts and are big.
    original: Option<Contribution>,
}

/// All contributions share one id space (`unregister` takes any id).
#[derive(Default)]
pub struct Registry {
    entries: HashMap<String, Entry>,
    /// Ids in the order they were registered.
    order: Vec<String>,
}

impl Registry {
    pub fn contains(&self, id: &str) -> bool {
        self.entries.contains_key(id)
    }

    /// The contribution registered as `id` (not for icons).
    pub fn get(&self, id: &str) -> Option<&Contribution> {
        self.entries.get(id)?.original.as_ref()
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Contribution> {
        self.entries.get_mut(id)?.original.as_mut()
    }

    /// Whether `id` is a registered command.
    pub fn is_command(&self, id: &str) -> bool {
        matches!(self.get(id), Some(Contribution::Command { .. }))
    }

    /// Whether `id` is a registered icon.
    pub fn is_icon(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|e| e.original.is_none())
    }

    pub fn setting(&self, id: &str) -> Option<&Setting> {
        match self.get(id) {
            Some(Contribution::Setting(s)) => Some(s),
            _ => None,
        }
    }

    /// Records `contribution` (the caller checked that its id is free).
    pub fn add(&mut self, parents: &[&str], contribution: Contribution) {
        let id = contribution.id().to_owned();
        let original = (!matches!(contribution, Contribution::Icon(_))).then_some(contribution);
        let parents = parents.iter().filter(|p| !p.is_empty()).map(|&p| p.to_owned()).collect();
        self.entries.insert(id.clone(), Entry { parents, original });
        self.order.push(id);
    }

    /// Puts `contribution` in the place of the one registered under its id (the caller checked that there is one).
    pub fn replace(&mut self, contribution: Contribution) {
        if let Some(entry) = self.entries.get_mut(contribution.id()) {
            entry.original = Some(contribution);
        }
    }

    /// Removes `id` and what depends on it; returns the removed ids (empty: no such id).
    pub fn remove(&mut self, id: &str) -> Vec<String> {
        if self.entries.remove(id).is_none() {
            return Vec::new();
        }
        let mut removed: Vec<String> = Vec::new();
        self.entries.retain(|child, entry| {
            let keep = !entry.parents.iter().any(|p| p == id);
            if !keep {
                removed.push(child.clone());
            }
            keep
        });
        removed.push(id.to_owned());
        self.order.retain(|o| !removed.contains(o));
        removed
    }

    /// The registered contributions with texts, in the order they were registered.
    pub fn originals(&self) -> impl Iterator<Item = &Contribution> {
        self.order.iter().filter_map(|id| self.entries.get(id)?.original.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Button;

    fn command(id: &str) -> Contribution {
        Contribution::Command { id: id.into(), title: id.into(), description: String::new(), shortcut: String::new() }
    }

    #[test]
    fn removing_a_command_takes_its_buttons_along() {
        let mut r = Registry::default();
        r.add(&[], command("run"));
        let button = Button { id: "b".into(), command: "run".into(), ..Button::default() };
        r.add(&["run", ""], Contribution::Button(button));
        r.add(&[], command("other"));
        let mut removed = r.remove("run");
        removed.sort();
        assert_eq!(removed, ["b", "run"]);
        assert_eq!(r.originals().map(Contribution::id).collect::<Vec<_>>(), ["other"]);
        assert!(r.remove("run").is_empty());
    }
}
