//! The plugins' data per folder (API 0.2): which marks each item has (several since API 0.4) and a status bar
//! text. A plugin hands it over for a whole folder at once; it is kept here and the lists paint, sort, group and
//! filter from it – nothing is asked per row. The data of a folder is shared with the lists showing it ([`Arc`]); a
//! change replaces only the changed plugin's part. In a plugin's virtual folder the items are named by their paths.
//! Per-item cell texts (API 0.5) and what a column's value of an item is are in [`cells`].

mod cells;

pub use cells::{ColumnValue, Value};

use super::view::{PluginMark, ViewContributions};
use crate::icons::IconSet;
use filemar_plugin_host::client::{Cell, FolderData, FolderPart};
use gpui::Rgba;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Folders kept at most; the least recently set go first.
const MAX_FOLDERS: usize = 256;
/// Items with marks or cells kept of folders no list shows (a 100k folder's cell texts are ~25 MB).
const MAX_UNSHOWN_ENTRIES: usize = 20_000;
/// Data younger than this is never dropped for its size (the list showing it may not have taken it yet).
const TAKE_TIME: Duration = Duration::from_secs(2);

/// The marks of one item: one (no allocation of its own) or several, in the plugin's order.
#[derive(Debug)]
enum Marks {
    One(Arc<PluginMark>),
    Many(Box<[Arc<PluginMark>]>),
}

impl Marks {
    fn all(&self) -> &[Arc<PluginMark>] {
        match self {
            Marks::One(m) => std::slice::from_ref(m),
            Marks::Many(m) => m,
        }
    }

    fn push(&mut self, mark: Arc<PluginMark>) {
        if self.all().iter().any(|m| Arc::ptr_eq(m, &mark)) {
            return;
        }
        let mut all = self.all().to_vec();
        all.push(mark);
        *self = Marks::Many(all.into());
    }
}

/// One plugin's data of one folder.
#[derive(Debug)]
pub struct PluginFolder {
    pub plugin: String,
    /// Item name → its marks.
    items: Arc<HashMap<String, Marks>>,
    pub status: String,
    /// Some mark has an icon or an overlay.
    icons: bool,
    /// Some mark tints its item's row.
    tints: bool,
    /// The columns the marks show their texts in.
    mark_columns: Vec<String>,
    /// Column id → item name → the item's cell text there (API 0.5).
    cells: cells::Cells,
}

impl PluginFolder {
    /// The data with `items` as its marks.
    fn with_marks(self, items: HashMap<String, Marks>) -> PluginFolder {
        let all = || items.values().flat_map(Marks::all);
        let icons = all().any(|m| m.icon.is_some() || m.overlay.is_some());
        let tints = all().any(|m| m.tint_row);
        let mut mark_columns: Vec<String> = Vec::new();
        for mark in all().filter(|m| !m.column.is_empty()) {
            if !mark_columns.contains(&mark.column) {
                mark_columns.push(mark.column.clone());
            }
        }
        PluginFolder { items: Arc::new(items), icons, tints, mark_columns, ..self }
    }
}

/// The marks of a folder by item: `named` are (item name, mark id) pairs; marks the plugin did not register are
/// left out.
fn marks_by_item(plugin: &str, named: Vec<(String, String)>, view: &ViewContributions) -> HashMap<String, Marks> {
    let mut items: HashMap<String, Marks> = HashMap::with_capacity(named.len());
    for (name, mark) in named {
        let Some(mark) = view.mark(plugin, &mark).cloned() else { continue };
        match items.entry(name) {
            std::collections::hash_map::Entry::Occupied(mut e) => e.get_mut().push(mark),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(Marks::One(mark));
            }
        }
    }
    items
}

/// Every plugin's data of one folder.
#[derive(Debug, Default)]
pub struct FolderMarks {
    plugins: Vec<Arc<PluginFolder>>,
}

impl FolderMarks {
    /// How many items have marks or cells here (what the data's size goes by).
    fn entries(&self) -> usize {
        self.plugins.iter().map(|p| p.items.len() + p.cells.values().map(|c| c.len()).sum::<usize>()).sum()
    }

    /// Whether `plugin` has data for the folder (its columns show).
    pub fn has(&self, plugin: &str) -> bool {
        self.plugins.iter().any(|p| p.plugin == plugin)
    }

    /// Whether `plugin` has values for its column `column` here – cell texts, or marks that show there (a field
    /// of API 0.9 is a column only where it has values).
    pub fn uses(&self, plugin: &str, column: &str) -> bool {
        let data = self.plugins.iter().find(|p| p.plugin == plugin);
        data.is_some_and(|d| d.cells.contains_key(column) || d.mark_columns.iter().any(|c| c == column))
    }

    /// The marks of item `name` that `plugin` shows in its column `column`, in the plugin's order.
    pub fn marks<'a>(&'a self, plugin: &str, column: &'a str, name: &str) -> impl Iterator<Item = &'a PluginMark> {
        let data = self.plugins.iter().find(|p| p.plugin == plugin);
        let marks = data.and_then(|d| d.items.get(name)).map_or(&[][..], Marks::all);
        marks.iter().map(|m| &**m).filter(move |m| m.column == column)
    }

    /// Whether item `name` has `plugin`'s mark `mark`.
    pub fn has_mark(&self, plugin: &str, mark: &str, name: &str) -> bool {
        let data = self.plugins.iter().find(|p| p.plugin == plugin);
        data.and_then(|d| d.items.get(name)).is_some_and(|m| m.all().iter().any(|m| m.id == mark))
    }

    /// The color of item `name`'s name: from the first mark (of the first plugin) that asks for it.
    pub fn name_color(&self, name: &str, dark: bool) -> Option<Rgba> {
        self.item_marks(name).find(|m| m.color_name).and_then(|m| m.color(dark))
    }

    /// The icon and the overlay plugins give item `name` (the first mark with one wins).
    pub fn icons<'a>(&'a self, name: &str) -> (Option<&'a IconSet>, Option<&'a IconSet>) {
        let icon = self.item_marks(name).find_map(|m| m.icon.as_ref());
        let overlay = self.item_marks(name).find_map(|m| m.overlay.as_ref());
        (icon, overlay)
    }

    /// The row tint of item `name`: the color of its first mark (of the first plugin) that tints the row.
    pub fn row_tint(&self, name: &str, dark: bool) -> Option<Rgba> {
        self.item_marks(name).find(|m| m.tint_row).and_then(|m| m.color(dark))
    }

    /// Whether any mark here tints rows (the lists skip the lookups otherwise).
    pub fn has_tints(&self) -> bool {
        self.plugins.iter().any(|p| p.tints)
    }

    /// Every plugin's marks of item `name`.
    fn item_marks<'a, 'n>(&'a self, name: &'n str) -> impl Iterator<Item = &'a PluginMark> + use<'a, 'n> {
        self.plugins.iter().filter_map(move |p| p.items.get(name)).flat_map(Marks::all).map(|m| &**m)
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
    /// Folder → its data, the generation that set it and when.
    folders: HashMap<PathBuf, (Arc<FolderMarks>, u64, Instant)>,
    /// Bumped on every change: a list compares it with the one it last read and fetches its folder's data again.
    pub generation: u64,
}

impl FolderCache {
    /// The data of `folder`, if any plugin set some.
    pub fn get(&self, folder: &Path) -> Option<Arc<FolderMarks>> {
        self.folders.get(folder).map(|(marks, ..)| marks.clone())
    }

    /// Takes `plugin`'s data of a folder, replacing its previous data there. Marks the plugin did not register are
    /// left out.
    pub fn set(&mut self, plugin: &str, mut data: FolderData, view: &ViewContributions) {
        // In a level of a virtual file system entries are named by their addresses: kept as what follows the level
        // (what lists look items up by); names that are no entries of the level name nothing.
        if filemar_core::virtual_folder::vfs_level(Path::new(&data.folder)).is_some() {
            let rest = |name: &mut String| match filemar_core::chain::rest(&data.folder, name) {
                Some(rest) => {
                    *name = rest.to_owned();
                    true
                }
                None => false,
            };
            data.marks.retain_mut(|(name, _)| rest(name));
            data.cells.retain_mut(|cell| rest(&mut cell.name));
        }
        let empty = PluginFolder {
            plugin: plugin.to_owned(),
            items: Arc::default(),
            status: data.status,
            icons: false,
            tints: false,
            mark_columns: Vec::new(),
            cells: cells::by_column(data.cells),
        };
        let part = empty.with_marks(marks_by_item(plugin, data.marks, view));
        self.store(PathBuf::from(data.folder), part);
    }

    /// Takes one part of `plugin`'s data of `folder` (API 0.9), replacing that part and keeping the others.
    pub fn update(&mut self, plugin: &str, folder: String, part: FolderPart, view: &ViewContributions) {
        // As in `set`: nodes are named by what follows the level.
        let level = filemar_core::virtual_folder::vfs_level(Path::new(&folder)).is_some();
        let named = |mut pairs: Vec<(String, String)>| {
            if level {
                pairs.retain_mut(|(name, _)| match filemar_core::chain::rest(&folder, name) {
                    Some(rest) => {
                        *name = rest.to_owned();
                        true
                    }
                    // A node that stands for a real file is looked up by that file's full path.
                    None => Path::new(name).is_absolute(),
                });
            }
            pairs
        };
        let path = PathBuf::from(&folder);
        let previous =
            self.folders.get(&path).and_then(|(marks, ..)| marks.plugins.iter().find(|p| p.plugin == plugin));
        let previous = match previous {
            Some(p) => PluginFolder {
                plugin: p.plugin.clone(),
                items: p.items.clone(),
                status: p.status.clone(),
                icons: p.icons,
                tints: p.tints,
                mark_columns: p.mark_columns.clone(),
                cells: p.cells.clone(),
            },
            None => PluginFolder {
                plugin: plugin.to_owned(),
                items: Arc::default(),
                status: String::new(),
                icons: false,
                tints: false,
                mark_columns: Vec::new(),
                cells: cells::Cells::new(),
            },
        };
        let new = match part {
            FolderPart::Marks(marks) => previous.with_marks(marks_by_item(plugin, named(marks), view)),
            FolderPart::Values { field, values } => {
                let cells = named(values).into_iter().map(|(name, text)| Cell { name, column: field.clone(), text });
                let mut all = previous.cells.clone();
                // Without values the field is no column of the folder.
                all.remove(&field);
                all.extend(cells::by_column(cells.collect()));
                PluginFolder { cells: all, ..previous }
            }
            FolderPart::Status(status) => PluginFolder { status, ..previous },
        };
        self.store(path, new);
    }

    /// Makes `part` its plugin's data of `folder`.
    fn store(&mut self, folder: PathBuf, part: PluginFolder) {
        let plugin = part.plugin.clone();
        let (plugin, part) = (plugin.as_str(), Arc::new(part));
        self.generation += 1;
        let generation = self.generation;
        let mut plugins: Vec<Arc<PluginFolder>> = self
            .folders
            .get(&folder)
            .map(|(marks, ..)| marks.plugins.iter().filter(|p| p.plugin != plugin).cloned().collect())
            .unwrap_or_default();
        plugins.push(part);
        self.folders.insert(folder.clone(), (Arc::new(FolderMarks { plugins }), generation, Instant::now()));
        self.trim(&folder);
    }

    /// Keeps at most [`MAX_FOLDERS`] folders, and the data no list shows (only the cache holds it) within
    /// [`MAX_UNSHOWN_ENTRIES`]; the least recently set go first. A plugin sends a folder's data again when it is shown.
    /// `new` and data set in the last [`TAKE_TIME`] stay: the lists showing them take them in their next frame.
    fn trim(&mut self, new: &Path) {
        let now = Instant::now();
        let unshown = |(m, _, at): &(Arc<FolderMarks>, u64, Instant)| {
            Arc::strong_count(m) == 1 && now.duration_since(*at) >= TAKE_TIME
        };
        let held = self.folders.iter().filter(|(f, e)| *f != new && unshown(e));
        let mut held: usize = held.map(|(_, (m, ..))| m.entries()).sum();
        while self.folders.len() > MAX_FOLDERS || held > MAX_UNSHOWN_ENTRIES {
            let over_count = self.folders.len() > MAX_FOLDERS;
            let oldest = self
                .folders
                .iter()
                .filter(|(f, e)| *f != new && (over_count || unshown(e)))
                .min_by_key(|(_, (_, set, _))| *set)
                .map(|(f, e)| (f.clone(), unshown(e).then(|| e.0.entries())));
            let Some((folder, entries)) = oldest else { break };
            self.folders.remove(&folder);
            held = held.saturating_sub(entries.unwrap_or(0));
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

    /// Makes every entry `by` older (tests of [`TAKE_TIME`]).
    #[cfg(test)]
    pub fn age(&mut self, by: Duration) {
        for (.., at) in self.folders.values_mut() {
            *at = at.checked_sub(by).unwrap_or(*at);
        }
    }

    fn drop_plugin_in(&mut self, plugin: &str, within: impl Fn(&Path) -> bool) {
        let mut changed = false;
        self.folders.retain(|folder, (marks, ..)| {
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
        FolderData { folder: folder.into(), marks, status: status.into(), cells: Vec::new() }
    }

    #[test]
    fn a_part_replaces_itself_and_keeps_the_others() {
        let (view, mut cache) = (view(), FolderCache::default());
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        let folder = || "/w".to_owned();
        cache.update("git", folder(), FolderPart::Marks(vec![pair("a.rs", "m")]), &view);
        let values = FolderPart::Values { field: "size".into(), values: vec![pair("a.rs", "1500")] };
        cache.update("git", folder(), values, &view);
        cache.update("git", folder(), FolderPart::Status("Git: main".into()), &view);
        let marks = cache.get(Path::new("/w")).unwrap();
        assert_eq!(marks.marks("git", "c", "a.rs").count(), 1);
        assert_eq!(marks.cell("git", "size", "a.rs").map(|t| t.as_ref()), Some("1500"));
        assert_eq!(marks.statuses().collect::<Vec<_>>(), ["Git: main"]);
        // A field is a column where it has values or marks show in it.
        assert!(marks.uses("git", "size") && marks.uses("git", "c") && !marks.uses("git", "other"));
        cache.update("git", folder(), FolderPart::Marks(Vec::new()), &view);
        cache.update("git", folder(), FolderPart::Values { field: "size".into(), values: Vec::new() }, &view);
        let marks = cache.get(Path::new("/w")).unwrap();
        assert!(marks.marks("git", "c", "a.rs").next().is_none() && !marks.uses("git", "c"));
        assert!(marks.cell("git", "size", "a.rs").is_none() && !marks.uses("git", "size"));
        assert_eq!(marks.statuses().collect::<Vec<_>>(), ["Git: main"], "the status stays");
    }

    #[test]
    fn data_of_two_plugins_lives_side_by_side() {
        let (view, mut cache) = (view(), FolderCache::default());
        cache.set("git", data("/w", &[("a.rs", "m"), ("b.rs", "unknown")], "Git: main"), &view);
        cache.set("tags", data("/w", &[("b.rs", "red")], ""), &view);
        let marks = cache.get(Path::new("/w")).unwrap();
        assert_eq!(marks.marks("git", "c", "a.rs").next().map(|m| m.text.as_ref()), Some("M"));
        assert!(marks.marks("git", "c", "b.rs").next().is_none(), "an unknown mark is left out");
        assert!(marks.marks("git", "other", "a.rs").next().is_none(), "another column");
        assert_eq!(marks.name_color("b.rs", false), Some(gpui::rgb(0xFF0000)));
        assert_eq!(marks.statuses().collect::<Vec<_>>(), ["Git: main"]);
    }

    #[test]
    fn entries_of_a_level_are_named_by_their_addresses() {
        let (view, mut cache) = (view(), FolderCache::default());
        let level = filemar_core::chain::path("tags", "fs", &["a"]);
        let entry = |segments: &[&str]| filemar_core::chain::path("tags", "fs", segments);
        let (plain, deep, odd) = (entry(&["a", "x.txt"]), entry(&["a", "deep", "y"]), entry(&["a", ".."]));
        let elsewhere = entry(&["b", "x.txt"]);
        let named = [(plain.as_str(), "red"), (deep.as_str(), "red"), (odd.as_str(), "red")];
        let other = [(elsewhere.as_str(), "red"), ("x.txt", "red")];
        cache.set("tags", data(&level, &[named.as_slice(), other.as_slice()].concat(), ""), &view);
        let marks = cache.get(Path::new(&level)).unwrap();
        let marked = |key: &str| marks.marks("tags", "c", key).next().is_some();
        // What a list looks an entry up by: what follows the level in its address.
        assert!(marked("x.txt") && marked("deep/y") && marked("%2E%2E"));
        assert_eq!(marks.entries(), 3, "a bare id and an entry of another level name nothing");
    }

    #[test]
    fn a_node_of_a_level_that_stands_for_a_real_file_is_marked_by_its_full_path() {
        let (view, mut cache) = (view(), FolderCache::default());
        let level = filemar_core::chain::path("tags", "fs", &["a"]);
        let real = if cfg!(windows) { r"C:\w\x.txt" } else { "/w/x.txt" };
        let marks = vec![(real.to_owned(), "red".to_owned()), ("x.txt".to_owned(), "red".to_owned())];
        cache.update("tags", level.clone(), FolderPart::Marks(marks), &view);
        let marks = cache.get(Path::new(&level)).unwrap();
        assert!(marks.marks("tags", "c", real).next().is_some());
        assert_eq!(marks.entries(), 1, "a bare name names nothing");
    }

    #[test]
    fn an_item_can_have_several_marks() {
        let (mut view, mut cache) = (view(), FolderCache::default());
        view.add_mark("tags", Mark { id: "blue".into(), column: "c".into(), text: "B".into(), ..Mark::default() });
        cache.set("tags", data("/w", &[("a", "red"), ("a", "blue"), ("b", "blue"), ("a", "red")], ""), &view);
        let marks = cache.get(Path::new("/w")).unwrap();
        let texts: Vec<&str> = marks.marks("tags", "c", "a").map(|m| m.text.as_ref()).collect();
        assert_eq!(texts, ["M", "B"], "in order, a repeated mark once");
        assert!(marks.has_mark("tags", "blue", "b") && !marks.has_mark("tags", "red", "b"));
        let counts: Vec<(String, usize)> =
            marks.column_values("tags", "c").into_iter().map(|v| (v.label.to_string(), v.count)).collect();
        assert_eq!(counts, [("B".to_owned(), 2), ("Modified".to_owned(), 1)]);
    }

    #[test]
    fn new_data_replaces_only_that_plugin() {
        let (view, mut cache) = (view(), FolderCache::default());
        cache.set("git", data("/w", &[("a.rs", "m")], ""), &view);
        cache.set("tags", data("/w", &[("b.rs", "red")], ""), &view);
        cache.set("git", data("/w", &[], "Git: dev"), &view);
        let marks = cache.get(Path::new("/w")).unwrap();
        assert!(marks.has("git") && marks.marks("git", "c", "a.rs").next().is_none());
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
