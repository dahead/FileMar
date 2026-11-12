//! What the plugin's thread and its worker share: the store, the folders shown lately, and how the tags appear in
//! filemar – a mark per tag (its name in the "Tags" column in its color, a dot over the item's icon), the
//! navigation pane section "Tags" (every tagged item, then each tag) and the virtual folders behind its entries.

use crate::store::{Store, Tag};
use filemar_plugin_api::{Color, Host, Icon, Mark, SidebarEntry};
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The column the tags' names go into.
pub const COLUMN: &str = "column";
/// The navigation pane section.
pub const SECTION: &str = "tag-list";
/// The virtual folder of one tag (its name is the argument) and the one of every tagged item.
pub const TAG_FOLDER: &str = "tag";
pub const ALL_FOLDER: &str = "all";
/// The icon of the section's first entry and of the virtual folders.
pub const TAG_ICON: &str = "tag-icon";
/// Folders remembered as shown lately.
const RECENT: usize = 64;

pub struct Shared {
    pub host: Host,
    store: Mutex<Store>,
    recent: Mutex<VecDeque<String>>,
    /// What each open dialog is for.
    pub dialogs: crate::dialogs::Open,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub fn new(host: Host, store: Store) -> Shared {
        Shared { host, store: Mutex::new(store), recent: Mutex::default(), dialogs: Default::default() }
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        lock(&self.store)
    }

    /// `text` in filemar's language with `{}` replaced by `args` in turn.
    pub fn text(&self, text: &str, args: &[&str]) -> String {
        let mut out = self.host.translate(text);
        for arg in args {
            out = out.replacen("{}", arg, 1);
        }
        out
    }

    /// [`Self::text`] with `one` for a single item (its `{}` get `args`), else `many` (its first `{}` gets `n`, the
    /// others `args`).
    pub fn count(&self, n: usize, one: &str, many: &str, args: &[&str]) -> String {
        let n_text = n.to_string();
        let mut all = vec![n_text.as_str()];
        all.extend_from_slice(args);
        if n == 1 { self.text(one, args) } else { self.text(many, &all) }
    }

    /// Remembers a folder a list showed.
    pub fn remember(&self, folder: &str) {
        let mut recent = lock(&self.recent);
        recent.retain(|f| f != folder);
        if recent.len() == RECENT {
            recent.pop_front();
        }
        recent.push_back(folder.to_owned());
    }

    /// The folders shown lately, oldest first.
    pub fn recent(&self) -> Vec<String> {
        lock(&self.recent).iter().cloned().collect()
    }

    /// Registers the mark and the dot of `tag` (again: after a rename or a new color).
    pub fn register_tag(&self, tag: &Tag) {
        let (mark, icon) = (tag.mark_id(), tag.icon_id());
        let _ = self.host.unregister(&mark);
        let _ = self.host.unregister(&icon);
        let pixels = dot(16, tag.color);
        let registered = self
            .host
            .register_icon(&Icon { id: &icon, width: 16, height: 16, rgba: &pixels, ..Icon::default() })
            .and_then(|()| {
                self.host.register_mark(&Mark {
                    id: &mark,
                    column: COLUMN,
                    text: &tag.name,
                    label: &tag.name,
                    color: Color::rgb(tag.color),
                    overlay: &icon,
                    ..Mark::default()
                })
            });
        if let Err(e) = registered {
            self.host.warn(&format!("cannot register the tag {}: {e}", tag.name));
        }
    }

    pub fn unregister_tag(&self, tag: &Tag) {
        let _ = self.host.unregister(&tag.mark_id());
        let _ = self.host.unregister(&tag.icon_id());
    }

    /// The path of the virtual folder of tag `name`.
    pub fn tag_path(&self, name: &str) -> String {
        self.host.virtual_path(TAG_FOLDER, name)
    }

    /// The tag whose virtual folder `path` is.
    pub fn tag_of_path(&self, path: &str) -> Option<String> {
        let prefix = self.tag_path("");
        path.strip_prefix(&prefix)?.strip_prefix('/').filter(|t| !t.is_empty()).map(str::to_owned)
    }

    /// Sets the section's entries: every tagged item, then each tag with its number of known items.
    pub fn publish_sidebar(&self, store: &Store) {
        let all = self.host.virtual_path(ALL_FOLDER, "");
        let all_label = self.host.translate("All tagged items");
        let all_tip = self.count(store.index.len(), "1 item", "{} items", &[]);
        let paths: Vec<String> = store.tags.iter().map(|t| self.tag_path(&t.name)).collect();
        let counts = store.counts();
        let count = |t: &Tag| counts.get(t.name.as_str()).copied().unwrap_or(0);
        let tips: Vec<String> = store.tags.iter().map(|t| self.count(count(t), "1 item", "{} items", &[])).collect();
        let mut entries = vec![SidebarEntry {
            label: &all_label,
            path: &all,
            tooltip: &all_tip,
            icon: TAG_ICON,
            ..Default::default()
        }];
        for ((tag, path), tip) in store.tags.iter().zip(&paths).zip(&tips) {
            entries.push(SidebarEntry {
                label: &tag.name,
                path,
                tooltip: tip,
                color: Color::rgb(tag.color),
                ..Default::default()
            });
        }
        if let Err(e) = self.host.set_sidebar_entries(SECTION, &entries) {
            self.host.warn(&format!("cannot show the tags in the navigation pane: {e}"));
        }
    }

    /// Lists showing a tag's virtual folder (any tag) or the one of every tagged item read it again.
    pub fn refresh_views(&self) {
        let _ = self.host.refresh(Some(&self.tag_path("")));
        let _ = self.host.refresh(Some(&self.host.virtual_path(ALL_FOLDER, "")));
    }
}

/// A filled circle in `color` (`0xRRGGBB`), `size` × `size` pixels of straight RGBA.
pub fn dot(size: u32, color: u32) -> Vec<u8> {
    let [_, r, g, b] = color.to_be_bytes();
    let c = size as f32 / 2.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let alpha = ((c - 0.5 - d + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            rgba.extend_from_slice(&[r, g, b, alpha]);
        }
    }
    rgba
}

/// A gray tag (a label with a hole, pointing left), `size` × `size` pixels of straight RGBA.
pub fn tag_icon(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let dy = (py - 0.5).abs();
            // The body from 0.38 to 0.92, the point narrowing to 0.08.
            let half = if px >= 0.38 { 0.28 } else { 0.28 * (px - 0.08) / 0.30 };
            let hole = ((px - 0.34).powi(2) + (py - 0.5).powi(2)).sqrt() < 0.07;
            let inside = (0.08..=0.92).contains(&px) && dy <= half && !hole;
            rgba.extend_from_slice(&[0x8B, 0x8D, 0x98, if inside { 255 } else { 0 }]);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_have_one_pixel_each() {
        assert_eq!(dot(16, 0xFF0000).len(), 16 * 16 * 4);
        assert_eq!(tag_icon(32).len(), 32 * 32 * 4);
    }

    #[test]
    fn a_dot_is_opaque_in_the_middle_and_clear_in_the_corner() {
        let pixels = dot(16, 0x00FF00);
        let at = |x: usize, y: usize| pixels[(y * 16 + x) * 4 + 3];
        assert_eq!((at(8, 8), at(0, 0)), (255, 0));
    }
}
