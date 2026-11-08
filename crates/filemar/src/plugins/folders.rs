//! The plugins' data per folder (API 0.2): which mark each item has and a status bar text. A plugin hands it over
//! for a whole folder at once; it is kept here and the lists paint from it – nothing is asked per row. The data of
//! a folder is shared with the lists showing it ([`Arc`]); a change replaces only the changed plugin's part.

use super::view::{PluginMark, ViewContributions};
use filemar_plugin_host::client::FolderData;
use gpui::Rgba;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Folders kept at most; the least recently set go first.
const MAX_FOLDERS: usize = 256;

/// One plugin's data of one folder.
#[derive(Debug)]
pub struct PluginFolder {
    pub plugin: String,
    /// Item name → its mark.
    items: HashMap<String, Arc<PluginMark>>,
    pub status: String,
    /// Some mark has an icon or an overlay.
    icons: bool,
}

/// Every plugin's data of one folder.
#[derive(Debug, Default)]
pub struct FolderMarks {
    plugins: Vec<Arc<PluginFolder>>,
}

impl FolderMarks {
    /// Whether `plugin` has data for the folder (its columns show).
    pub fn has(&self, plugin: &str) -> bool {
        self.plugins.iter().any(|p| p.plugin == plugin)
    }

    /// The mark of item `name` that `plugin` shows in its column `column`.
    pub fn mark(&self, plugin: &str, column: &str, name: &str) -> Option<&PluginMark> {
        let data = self.plugins.iter().find(|p| p.plugin == plugin)?;
        data.items.get(name).map(|m| &**m).filter(|m| m.column == column)
    }

    /// The color of item `name`'s name: from the first plugin whose mark asks for it.
    pub fn name_color(&self, name: &str, dark: bool) -> Option<Rgba> {
        self.plugins.iter().find_map(|p| p.items.get(name).filter(|m| m.color_name).and_then(|m| m.color(dark)))
    }

    /// The icon and the overlay plugins give item `name` (the first plugin with one wins).
    pub fn icons(&self, name: &str) -> (Option<&crate::icons::Icon>, Option<&crate::icons::Icon>) {
        let mut marks = self.plugins.iter().filter_map(|p| p.items.get(name));
        let icon = marks.clone().find_map(|m| m.icon.as_ref());
        let overlay = marks.find_map(|m| m.overlay.as_ref());
        (icon, overlay)
    }

    /// Whether any plugin gives an item an icon or an overlay here (the lists skip the lookups otherwise).
    pub fn has_icons(&self) -> bool {
        self.plugins.iter().any(|p| p.icons)
    }

    /// The plugins' status bar texts, in the order they set them.
    pub fn statuses(&self) -> impl Iterator<Item = &str> {
        self.plugins.iter().map(|p| p.status.as_str()).filter(|s| !s.is_empty())
    }
}

/// The folder data of every running plugin.
#[derive(Default)]
pub struct FolderCache {
    folders: HashMap<PathBuf, (Arc<FolderMarks>, u64)>,
    /// Bumped on every change: a list compares it with the one it last read and fetches its folder's data again.
    pub generation: u64,
}

impl FolderCache {
    /// The data of `folder`, if any plugin set some.
    pub fn get(&self, folder: &Path) -> Option<Arc<FolderMarks>> {
        self.folders.get(folder).map(|(marks, _)| marks.clone())
    }

    /// Takes `plugin`'s data of a folder, replacing its previous data there. Marks the plugin did not register are
    /// left out.
    pub fn set(&mut self, plugin: &str, data: FolderData, view: &ViewContributions) {
        let items: HashMap<String, Arc<PluginMark>> =
            data.marks.into_iter().filter_map(|(name, mark)| Some((name, view.mark(plugin, &mark)?.clone()))).collect();
        let icons = items.values().any(|m| m.icon.is_some() || m.overlay.is_some());
        let part = Arc::new(PluginFolder { plugin: plugin.to_owned(), items, status: data.status, icons });
        self.generation += 1;
        let generation = self.generation;
        let folder = PathBuf::from(data.folder);
        let mut plugins: Vec<Arc<PluginFolder>> = self
            .folders
            .get(&folder)
            .map(|(marks, _)| marks.plugins.iter().filter(|p| p.plugin != plugin).cloned().collect())
            .unwrap_or_default();
        plugins.push(part);
        self.folders.insert(folder, (Arc::new(FolderMarks { plugins }), generation));
        if self.folders.len() > MAX_FOLDERS
            && let Some(oldest) = self.folders.iter().min_by_key(|(_, (_, set))| *set).map(|(f, _)| f.clone())
        {
            self.folders.remove(&oldest);
        }
    }

    /// Removes `plugin`'s data of `folder` (empty: of every folder).
    pub fn clear(&mut self, plugin: &str, folder: &str) {
        if folder.is_empty() {
            self.remove_plugin(plugin);
        } else {
            self.drop_plugin_in(plugin, |f| f == Path::new(folder));
        }
    }

    /// Removes everything of `plugin`.
    pub fn remove_plugin(&mut self, plugin: &str) {
        self.drop_plugin_in(plugin, |_| true);
    }

    pub fn clear_all(&mut self) {
        if !self.folders.is_empty() {
            self.folders.clear();
            self.generation += 1;
        }
    }

    fn drop_plugin_in(&mut self, plugin: &str, within: impl Fn(&Path) -> bool) {
        let mut changed = false;
        self.folders.retain(|folder, (marks, _)| {
            if !within(folder) || !marks.has(plugin) {
                return true;
            }
            changed = true;
            let rest: Vec<_> = marks.plugins.iter().filter(|p| p.plugin != plugin).cloned().collect();
            *marks = Arc::new(FolderMarks { plugins: rest });
            !marks.plugins.is_empty()
        });
        if changed {
            self.generation += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_host::client::Mark;

    fn view() -> ViewContributions {
        let mut view = ViewContributions::default();
        for (plugin, id, color, flags) in [("git", "m", 0xFFD2_9922, 1), ("tags", "red", 0xFFFF_0000, 1)] {
            let mark = Mark {
                id: id.into(),
                column: "c".into(),
                text: "M".into(),
                label: "Modified".into(),
                color,
                color_dark: 0,
                flags,
                ..Mark::default()
            };
            view.add_mark(plugin, mark);
        }
        view
    }

    fn data(folder: &str, marks: &[(&str, &str)], status: &str) -> FolderData {
        let marks = marks.iter().map(|(n, m)| (n.to_string(), m.to_string())).collect();
        FolderData { folder: folder.into(), marks, status: status.into() }
    }

    #[test]
    fn data_of_two_plugins_lives_side_by_side() {
        let (view, mut cache) = (view(), FolderCache::default());
        cache.set("git", data("/w", &[("a.rs", "m"), ("b.rs", "unknown")], "Git: main"), &view);
        cache.set("tags", data("/w", &[("b.rs", "red")], ""), &view);
        let marks = cache.get(Path::new("/w")).unwrap();
        assert_eq!(marks.mark("git", "c", "a.rs").map(|m| m.text.as_ref()), Some("M"));
        assert!(marks.mark("git", "c", "b.rs").is_none(), "an unknown mark is left out");
        assert!(marks.mark("git", "other", "a.rs").is_none(), "another column");
        assert_eq!(marks.name_color("b.rs", false), Some(gpui::rgb(0xFF0000)));
        assert_eq!(marks.statuses().collect::<Vec<_>>(), ["Git: main"]);
    }

    #[test]
    fn new_data_replaces_only_that_plugin() {
        let (view, mut cache) = (view(), FolderCache::default());
        cache.set("git", data("/w", &[("a.rs", "m")], ""), &view);
        cache.set("tags", data("/w", &[("b.rs", "red")], ""), &view);
        cache.set("git", data("/w", &[], "Git: dev"), &view);
        let marks = cache.get(Path::new("/w")).unwrap();
        assert!(marks.has("git") && marks.mark("git", "c", "a.rs").is_none());
        assert!(marks.name_color("b.rs", true).is_some());
    }

    #[test]
    fn clearing_and_removing_a_plugin() {
        let (view, mut cache) = (view(), FolderCache::default());
        cache.set("git", data("/w", &[("a.rs", "m")], ""), &view);
        cache.set("git", data("/x", &[("a.rs", "m")], ""), &view);
        cache.set("tags", data("/x", &[("b.rs", "red")], ""), &view);
        let before = cache.generation;
        cache.clear("git", "/w");
        assert!(cache.get(Path::new("/w")).is_none() && cache.generation > before);
        cache.remove_plugin("git");
        let x = cache.get(Path::new("/x")).unwrap();
        assert!(!x.has("git") && x.has("tags"));
    }

    #[test]
    fn the_cache_has_a_limit() {
        let (view, mut cache) = (view(), FolderCache::default());
        for i in 0..MAX_FOLDERS + 10 {
            cache.set("git", data(&format!("/f{i}"), &[], ""), &view);
        }
        assert_eq!(cache.folders.len(), MAX_FOLDERS);
        assert!(cache.get(Path::new("/f0")).is_none() && cache.get(Path::new("/f265")).is_some());
    }
}
