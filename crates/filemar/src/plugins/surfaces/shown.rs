//! Where the windows show surfaces, for the plugins' events (API 0.9): a surface that starts showing in a window, or
//! whose list there shows another folder, is `EVENT_SURFACE_SHOWN`; one that no window shows any more is
//! `EVENT_SURFACE_HIDDEN`, and the nodes kept for it are dropped. A canvas hears in addition where it starts and stops
//! showing, window by window (`EVENT_CANVAS_VISIBILITY`).

use super::Key;
use filemar_plugin_host::client::{CanvasEvent, CanvasInput, Event, SurfaceContent};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Window id → the surfaces it shows, each with the folder its list shows.
type Shown = HashMap<String, Vec<(Key, String)>>;

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Shown) -> R) -> R {
    f(SHOWN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// What the plugins hear because a window's surfaces changed: (plugin, event).
pub type Told = Vec<(String, Event)>;

/// Window `window` shows `now` (surface, folder): the events for what changed since it last said so.
pub fn window_shows(window: &str, now: Vec<(Key, String)>) -> Told {
    let (old, hidden) = with(|all| {
        let old = all.insert(window.to_owned(), now.clone()).unwrap_or_default();
        let shown_elsewhere = |key: &Key| all.values().flatten().any(|(k, _)| k == key);
        let hidden: Vec<Key> = old.iter().map(|(key, _)| key).filter(|key| !shown_elsewhere(key)).cloned().collect();
        (old, hidden)
    });
    let mut told = Told::new();
    let has = |list: &[(Key, String)], key: &Key| list.iter().any(|(k, _)| k == key);
    for (key, folder) in &now {
        if !old.iter().any(|(k, f)| k == key && f == folder) {
            let event =
                Event::SurfaceShown { surface: key.id.clone(), window: window.to_owned(), folder: folder.clone() };
            told.push((key.plugin.clone(), event));
        }
        if !has(&old, key) {
            told.extend(visibility(key, window, true));
        }
    }
    for (key, _) in old.iter().filter(|(key, _)| !has(&now, key)) {
        told.extend(visibility(key, window, false));
    }
    told.extend(hidden.into_iter().map(hide));
    told
}

/// A canvas starts or stops showing in `window`; `None` for other surfaces.
fn visibility(key: &Key, window: &str, visible: bool) -> Option<(String, Event)> {
    let def = super::get(key)?;
    matches!(def.surface.content, SurfaceContent::Canvas { .. }).then(|| {
        let input = CanvasInput::Visibility(visible);
        let event = CanvasEvent { surface: key.id.clone(), window: window.to_owned(), input };
        (key.plugin.clone(), Event::Canvas(event))
    })
}

/// Window `window` closed: the surfaces only it showed are hidden.
pub fn window_closed(window: &str) -> Told {
    let told = window_shows(window, Vec::new());
    with(|all| all.remove(window));
    told
}

/// The event for `key` that no window shows any more; the nodes kept for it go.
fn hide(key: Key) -> (String, Event) {
    super::nodes::forget(&key);
    (key.plugin, Event::SurfaceHidden { surface: key.id })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: &str) -> Key {
        Key { plugin: "shown-test".into(), id: id.into() }
    }

    fn kinds(told: &Told) -> Vec<String> {
        told.iter()
            .map(|(_, e)| match e {
                Event::SurfaceShown { surface, window, folder } => format!("shown {surface} {window} {folder}"),
                Event::SurfaceHidden { surface } => format!("hidden {surface}"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_surface_is_shown_per_window_and_folder_and_hidden_when_no_window_shows_it() {
        let (a, b) = (key("a"), key("b"));
        let told = window_shows("w1", vec![(a.clone(), "/x".into()), (b.clone(), "/x".into())]);
        assert_eq!(kinds(&told), ["shown a w1 /x", "shown b w1 /x"]);
        assert!(window_shows("w1", vec![(a.clone(), "/x".into()), (b.clone(), "/x".into())]).is_empty());
        assert_eq!(kinds(&window_shows("w2", vec![(a.clone(), "/y".into())])), ["shown a w2 /y"]);
        // Another folder in w1, and b goes: no other window shows it.
        assert_eq!(kinds(&window_shows("w1", vec![(a.clone(), "/z".into())])), ["shown a w1 /z", "hidden b"]);
        assert!(window_closed("w1").is_empty(), "w2 still shows a");
        assert_eq!(kinds(&window_closed("w2")), ["hidden a"]);
    }
}
