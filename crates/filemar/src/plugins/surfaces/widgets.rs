//! The values of the widget surfaces' controls (API 0.9): one state per surface that every window shows – the
//! plugin sets values, states and errors, the user's changes in one window reach the others. Each change counts up
//! [`version`]; a window compares it with the one it last took and takes what changed.

use super::Key;
use filemar_core::secret::Secret;
use filemar_plugin_host::client::FormField;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// One control's state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlState {
    /// Overwritten when dropped: it may be a password.
    pub value: Secret,
    pub enabled: bool,
    /// The plugin's error; empty: none.
    pub error: String,
    /// The version of its last change.
    pub changed: u64,
}

static STATE: Mutex<Option<HashMap<Key, HashMap<String, ControlState>>>> = Mutex::new(None);
static VERSION: AtomicU64 = AtomicU64::new(1);

fn with<R>(f: impl FnOnce(&mut HashMap<Key, HashMap<String, ControlState>>) -> R) -> R {
    f(STATE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// The version of the last change of any surface's controls.
pub fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

fn bump() -> u64 {
    VERSION.fetch_add(1, Ordering::Relaxed) + 1
}

/// The surface `key` was registered (again): its controls start with the values and states it names.
pub fn reset(key: &Key, controls: &[FormField]) {
    let changed = bump();
    let states = controls
        .iter()
        .filter(|c| !c.id.is_empty())
        .map(|c| {
            (c.id.clone(), ControlState { value: c.value.clone(), enabled: c.enabled, error: String::new(), changed })
        })
        .collect();
    with(|all| all.insert(key.clone(), states));
}

pub fn forget(key: &Key) {
    with(|all| all.remove(key));
    bump();
}

/// Changes the state of a control of `key` with `f`; false when there is no such control.
fn change(key: &Key, control: &str, f: impl FnOnce(&mut ControlState)) -> bool {
    let version = bump();
    with(|all| {
        let Some(state) = all.get_mut(key).and_then(|s| s.get_mut(control)) else { return false };
        f(state);
        state.changed = version;
        true
    })
}

/// The plugin or the user set a control's value.
pub fn set_value(key: &Key, control: &str, value: Secret) -> bool {
    change(key, control, |s| s.value = value)
}

pub fn set_enabled(key: &Key, control: &str, enabled: bool) -> bool {
    change(key, control, |s| s.enabled = enabled)
}

pub fn set_error(key: &Key, control: &str, error: String) -> bool {
    change(key, control, |s| s.error = error)
}

/// The state of a control of `key`.
pub fn get(key: &Key, control: &str) -> Option<ControlState> {
    with(|all| all.get(key)?.get(control).cloned())
}

/// The controls of `key` that changed after `since`, with their states.
pub fn changed_since(key: &Key, since: u64) -> Vec<(String, ControlState)> {
    with(|all| {
        let Some(states) = all.get(key) else { return Vec::new() };
        states.iter().filter(|(_, s)| s.changed > since).map(|(id, s)| (id.clone(), s.clone())).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_s_controls_start_anew_and_follow_every_change() {
        let key = Key { plugin: "widgets-test".into(), id: "s".into() };
        let field = |id: &str, value: &str| FormField {
            id: id.into(),
            value: value.into(),
            enabled: true,
            ..FormField::default()
        };
        reset(&key, &[field("a", "1"), field("b", ""), FormField::default()]);
        let start = version();
        assert_eq!(get(&key, "a").map(|s| s.value.as_str().to_owned()), Some("1".to_owned()));
        assert!(set_value(&key, "a", "2".into()) && set_error(&key, "b", "Wrong".into()));
        assert!(!set_value(&key, "nope", "x".into()), "no such control");
        let mut changed: Vec<String> = changed_since(&key, start).into_iter().map(|(id, _)| id).collect();
        changed.sort();
        assert_eq!(changed, ["a", "b"]);
        assert!(set_enabled(&key, "a", false));
        assert!(get(&key, "a").is_some_and(|s| !s.enabled && &*s.value == "2"));
        reset(&key, &[field("a", "9")]);
        assert_eq!(get(&key, "a").map(|s| (s.value.as_str().to_owned(), s.enabled)), Some(("9".to_owned(), true)));
        assert!(get(&key, "b").is_none(), "registered again: only its controls now");
        forget(&key);
        assert!(get(&key, "a").is_none());
    }
}
