//! What the canvas surfaces show (API 0.9, `abi::canvas`): the newest display list of each window (or of every
//! window), the transforms the plugin moved since, and the canvas's images as GPUI images. Lists replace each
//! other – only the newest is painted –, and the windows paint what is here (`crate::surface::canvas`).

use super::Key;
use filemar_plugin_api::canvas::DisplayList;
use filemar_plugin_host::client::CanvasPixels;
use gpui::RenderImage;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// A transform's values: (dx, dy, scale).
pub type Moved = [f32; 3];

#[derive(Default)]
struct Canvas {
    /// The newest list by window id; "" for every window without one of its own.
    lists: HashMap<String, Arc<DisplayList>>,
    /// Transforms moved after their list came: (window id or "", transform id) → values.
    moved: HashMap<(String, String), Moved>,
    images: HashMap<String, Arc<RenderImage>>,
    /// Counts the changes, so a window knows when to look again.
    version: u64,
}

/// What a window shows of a canvas now.
#[derive(Clone)]
pub struct Shown {
    pub list: Option<Arc<DisplayList>>,
    /// The transforms moved since the list came, by id.
    pub moved: HashMap<String, Moved>,
    pub images: HashMap<String, Arc<RenderImage>>,
    pub version: u64,
}

static CANVASES: Mutex<Option<HashMap<Key, Canvas>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<Key, Canvas>) -> R) -> R {
    f(CANVASES.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

fn change(key: &Key, f: impl FnOnce(&mut Canvas)) {
    with(|all| {
        let canvas = all.entry(key.clone()).or_default();
        f(canvas);
        canvas.version += 1;
    });
}

/// The plugin's new list for `window` (empty: every window, replacing the lists of single windows).
pub fn present(key: &Key, window: &str, list: DisplayList) {
    change(key, |c| {
        if window.is_empty() {
            c.lists.clear();
            c.moved.clear();
        } else {
            c.moved.retain(|(w, _), _| w != window);
        }
        c.lists.insert(window.to_owned(), Arc::new(list));
    });
}

/// The plugin moved the transform `transform` in `window` (empty: every window).
pub fn transform(key: &Key, window: &str, transform: &str, moved: Moved) {
    change(key, |c| {
        if window.is_empty() {
            c.moved.retain(|(_, t), _| t != transform);
        }
        c.moved.insert((window.to_owned(), transform.to_owned()), moved);
    });
}

/// The plugin's image `id`, or `None` when it removed it (or its pixels do not make an image).
pub fn image(key: &Key, id: &str, pixels: Option<CanvasPixels>) {
    let image = pixels.and_then(|p| crate::icons::icon_from_rgba(p.width, p.height, p.rgba.0)).map(|i| i.image);
    change(key, |c| match image {
        Some(image) => drop(c.images.insert(id.to_owned(), image)),
        None => drop(c.images.remove(id)),
    });
}

/// The change counter of `key`'s canvas (0: nothing shown yet).
#[cfg(test)]
fn version(key: &Key) -> u64 {
    with(|all| all.get(key).map_or(0, |c| c.version))
}

/// What `window` shows of `key`'s canvas.
pub fn shown(key: &Key, window: &str) -> Shown {
    with(|all| {
        let Some(c) = all.get(key) else {
            return Shown { list: None, moved: HashMap::new(), images: HashMap::new(), version: 0 };
        };
        let list = c.lists.get(window).or_else(|| c.lists.get("")).cloned();
        let mut moved: HashMap<String, Moved> = HashMap::new();
        // Every window's moves first, then this window's own over them.
        for own in [false, true] {
            let mine = |w: &String| if own { w == window } else { w.is_empty() };
            moved.extend(c.moved.iter().filter(|((w, _), _)| mine(w)).map(|((_, t), v)| (t.clone(), *v)));
        }
        Shown { list, moved, images: c.images.clone(), version: c.version }
    })
}

/// The surface was registered anew or removed: what it showed goes.
pub fn forget(key: &Key) {
    with(|all| all.remove(key));
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::canvas::{Rect, Rectangle};

    fn key() -> Key {
        Key { plugin: "canvas-test".into(), id: "c".into() }
    }

    fn list(width: f32) -> DisplayList {
        let mut list = DisplayList::default();
        list.push(Rectangle { rect: Rect::new(0.0, 0.0, width, 1.0), ..Rectangle::default() });
        list
    }

    fn width(shown: &Shown) -> Option<f32> {
        match &shown.list.as_ref()?.items[0].element {
            filemar_plugin_api::canvas::Element::Rect(r) => Some(r.rect.width),
            _ => None,
        }
    }

    #[test]
    fn a_window_shows_its_own_list_else_every_windows_and_moves_count_until_the_next_list() {
        let key = key();
        present(&key, "", list(1.0));
        present(&key, "w2", list(2.0));
        assert_eq!((width(&shown(&key, "w1")), width(&shown(&key, "w2"))), (Some(1.0), Some(2.0)));
        transform(&key, "", "view", [1.0, 2.0, 3.0]);
        transform(&key, "w2", "view", [4.0, 5.0, 6.0]);
        assert_eq!(shown(&key, "w1").moved.get("view"), Some(&[1.0, 2.0, 3.0]));
        assert_eq!(shown(&key, "w2").moved.get("view"), Some(&[4.0, 5.0, 6.0]), "a window's own move wins");
        present(&key, "w2", list(3.0));
        assert_eq!(shown(&key, "w2").moved.get("view"), Some(&[1.0, 2.0, 3.0]), "its own list drops its moves");
        let before = version(&key);
        present(&key, "", list(4.0));
        assert_eq!((width(&shown(&key, "w2")), shown(&key, "w2").moved.len()), (Some(4.0), 0));
        assert!(version(&key) > before);
        forget(&key);
        assert_eq!(version(&key), 0);
    }
}
