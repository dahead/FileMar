//! The navigation pane on the left: pinned folders (Windows: Explorer's, `pins.rs`), favorites and the platform's
//! locations (user folders, cloud folders, bookmarks, drives, network), grouped under headers that collapse with a
//! click; the user orders the sections and hides the unwanted ones (settings, header menu). The shown folder is
//! highlighted; click opens, middle click opens in a new tab, the context menu has the rest; folders expand into a
//! tree of their subfolders (`tree.rs`). Its width is
//! resizable and saved with the window's session. The rows are built once per change (settings, locations), the
//! window draws them (`app/sidebar.rs`).

mod bookmarks;
mod pins;
mod tree;

pub use bookmarks::{BookmarkState, SystemBookmarks};
pub use pins::{PinState, SystemPins};
pub use tree::Tree;

use filemar_core::i18n::t;
use filemar_core::paths::PathCase;
use filemar_core::places::PlaceList;
use filemar_core::settings::Settings;
use filemar_platform::{Location, LocationGroup, LocationKind};
use gpui::SharedString;
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum SideAction {
    Go(PathBuf),
    GoNewTab(PathBuf),
    NewWindow(PathBuf),
    Pin(PathBuf),
    Unpin(PathBuf),
    RemoveFavorite(PathBuf),
    /// A favorite file: open it, show it in its folder, remove it from the favorites.
    OpenFile(PathBuf),
    ShowInFolder(PathBuf),
    RemoveFavoriteFile(PathBuf),
    /// Move a section up (-1) or down (1) among the shown ones.
    MoveSection(Section, isize),
    /// Show (false) or hide (true) a section.
    HideSection(Section, bool),
    /// Open the settings page that manages the section's list (Pinned, Favorites, Bookmarks).
    Manage(Section),
    /// Connect a remembered network drive (path, share).
    Reconnect(PathBuf, String),
    /// Disconnect a network drive or unmount a network mount.
    Disconnect(PathBuf),
}

/// A section of the pane (order and visibility are settings).
pub use filemar_core::sidebar::SidebarSection as Section;

/// The platform's location group listed in `section` (`None` for the pinned folders and favorites).
fn location_group(section: Section) -> Option<LocationGroup> {
    Some(match section {
        Section::Pinned | Section::Favorites | Section::Plugins => return None,
        Section::QuickAccess => LocationGroup::User,
        Section::Cloud => LocationGroup::Cloud,
        Section::Bookmarks => LocationGroup::Bookmarks,
        Section::Drives => LocationGroup::Drives,
        Section::Network => LocationGroup::Network,
    })
}

#[derive(Clone, Debug)]
pub struct Row {
    pub section: Section,
    pub name: SharedString,
    pub path: PathBuf,
    pub indent: u8,
    /// Grayed out (disconnected network drive, unreachable location).
    pub dim: bool,
    /// A network location that did not answer (red mark).
    pub unreachable: bool,
    /// Network locations: whether connected, and the share (`\\\\server\\share`).
    pub network: Option<(bool, Option<String>)>,
    /// A favorite file (opens with its application; no drop target).
    pub file: bool,
    /// A subfolder shown by expanding a row (the folder tree), not an entry of the section itself.
    pub sub: bool,
    /// What the platform reports the location as (drives, network drives); `None` for other rows.
    pub kind: Option<LocationKind>,
    /// An entry of a plugin's section.
    pub plugin: Option<std::sync::Arc<PluginRow>>,
}

/// What an entry of a plugin's section brings along.
#[derive(Debug)]
pub struct PluginRow {
    /// The section's serial ([`crate::plugins::places::PluginSection::serial`]).
    pub section: u32,
    pub plugin: String,
    pub tooltip: SharedString,
    pub icon: Option<crate::icons::IconSet>,
    pub color: Option<gpui::Rgba>,
    pub color_dark: Option<gpui::Rgba>,
    /// The row is a node of this type of the plugin's.
    pub node_type: Option<String>,
    /// A node that is a container: a click shows its children in the list.
    pub container: bool,
    /// A node that expands into children the pane shows.
    pub has_children: bool,
}

impl PluginRow {
    /// A node that is no container: nothing to show in the list.
    pub fn inert(&self) -> bool {
        self.node_type.is_some() && !self.container
    }

    /// What filemar may ask of the row's node (`CAN_*` of its type); 0 for a row that is no node.
    pub fn capabilities(&self) -> u32 {
        self.node_type.as_ref().map_or(0, |id| crate::plugins::vfs::types::capabilities(&self.plugin, id))
    }

    /// The icon of the row's node type, for a node whose entry brings none (a favorite).
    pub fn type_icon(&self, view: &crate::plugins::view::ViewContributions) -> Option<crate::icons::IconSet> {
        let id = crate::plugins::vfs::types::get(&self.plugin, self.node_type.as_deref()?)?.icon.clone();
        (!id.is_empty()).then(|| view.icon(&self.plugin, &id).cloned()).flatten()
    }

    /// A favorite node: opened like its plugin's `open`.
    pub fn favorite(row: &Row) -> bool {
        row.section == Section::Favorites && row.plugin.is_some()
    }

    /// The entry's dot color in a light or dark theme.
    pub fn color(&self, dark: bool) -> Option<gpui::Rgba> {
        if dark { self.color_dark.or(self.color) } else { self.color }
    }
}

/// A header or a row of the pane.
#[derive(Clone, Debug)]
pub enum Entry {
    Header(Section),
    /// The header of a plugin's section: serial, title and settings key.
    PluginHeader(u32, SharedString, String),
    Row(Row),
}

/// See [`Sidebar::built`].
type BuiltFrom = (u64, bool, u64, u64, (u64, u64), u64);

/// What the pane's rows are built from besides the settings.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    /// The locations read at start (`None` while they are read).
    pub locations: Option<&'a [Location]>,
    pub net: &'a std::sync::Arc<crate::network::NetSnapshot>,
    pub pins: &'a PinState,
    /// The system's bookmarks, where the platform has them.
    pub bookmarks: Option<&'a BookmarkState>,
    pub places: &'a crate::plugins::places::Places,
    pub case: PathCase,
}

#[derive(Default)]
pub struct Sidebar {
    pub collapsed: HashSet<Section>,
    /// Collapsed plugin sections, by serial.
    pub collapsed_plugins: HashSet<u32>,
    /// Keyboard focus (F6): index of the highlighted row among the visible rows.
    pub focus: Option<usize>,
    /// What the entries were built from: settings version, whether the locations were known, the network
    /// monitor's snapshot, the tree's version, the system pins' and bookmarks' versions and the plugins' sections'
    /// version.
    built: Option<BuiltFrom>,
    pub entries: Vec<Entry>,
    /// This window asked to pin or unpin a folder: it shows the error if that fails.
    pub pin_pending: bool,
    /// The system pins reading last looked at.
    pub pins_seen: u64,
    /// The pane's width is being dragged.
    pub resizing: bool,
    /// Waiting for the locations (read in the background).
    pub waiting: bool,
    /// Expanded folders and their subfolders.
    pub tree: Tree,
    /// [`Tree::expanded_version`] of the folders the watcher was last given.
    pub watched_version: u64,
    /// Expanded nodes of plugins whose children nobody asked for yet (their plugin started again): the window
    /// asks.
    pub unread_nodes: Vec<PathBuf>,
}

impl Sidebar {
    /// Rebuilds the entries when the settings, the locations, the system's pinned folders or bookmarks changed.
    pub fn sync(&mut self, settings: &Settings, version: u64, sources: &Sources) {
        let Sources { locations, net, pins, bookmarks, places, case } = *sources;
        let systems = (pins.version, bookmarks.map_or(0, |b| b.version));
        let key = (version, locations.is_some(), net.version, self.tree.version, systems, places.generation);
        if self.built == Some(key) {
            return;
        }
        self.built = Some(key);
        self.entries.clear();
        let layout = &settings.sidebar_sections;
        for section in layout.ordered() {
            if layout.is_hidden(section) {
                continue;
            }
            if section == Section::Plugins {
                self.push_plugin_sections(settings, places);
                continue;
            }
            let hidden = &settings.hidden_places;
            let shown =
                |list: PlaceList, path: &std::path::Path| !hidden.is_hidden(list, &path.to_string_lossy(), case);
            let rows = match section {
                Section::Pinned => match &pins.folders {
                    Some(folders) => folders
                        .iter()
                        .filter(|p| shown(PlaceList::Pinned, p))
                        .map(|p| folder_row(section, p.clone()))
                        .collect(),
                    None => settings
                        .pinned_folders
                        .iter()
                        .map(PathBuf::from)
                        .filter(|p| shown(PlaceList::Pinned, p))
                        .map(|p| folder_row(section, p))
                        .collect(),
                },
                Section::Favorites => favorite_rows(settings, case),
                // The bookmarks are read again after every change (the start's locations are a single reading).
                Section::Bookmarks => match bookmarks {
                    Some(b) => {
                        let shown_marks: Vec<Location> =
                            b.entries.iter().filter(|l| shown(PlaceList::Bookmarks, &l.path)).cloned().collect();
                        location_rows(section, LocationGroup::Bookmarks, &shown_marks, net)
                    }
                    None => Vec::new(),
                },
                _ => match (locations, location_group(section)) {
                    (Some(locations), Some(group)) => location_rows(section, group, locations, net),
                    _ => Vec::new(),
                },
            };
            self.push_section(section, rows);
        }
    }

    fn push_section(&mut self, section: Section, rows: Vec<Row>) {
        if rows.is_empty() {
            return;
        }
        self.entries.push(Entry::Header(section));
        let mut all = Vec::with_capacity(rows.len());
        for row in rows {
            self.push_tree(row, &mut all);
        }
        self.entries.extend(all.into_iter().map(Entry::Row));
    }

    /// The plugins' sections with entries that the user did not hide.
    fn push_plugin_sections(&mut self, settings: &Settings, places: &crate::plugins::places::Places) {
        for section in places.sections() {
            if section.entries.is_empty() || settings.hidden_plugin_sections.contains(&section.key) {
                continue;
            }
            self.entries.push(Entry::PluginHeader(section.serial, section.title.clone(), section.key.clone()));
            for e in section.entries.iter() {
                self.push_plugin_entry(section, e, 0, places);
            }
        }
    }

    /// Appends the row of a plugin's entry and, while its node is expanded, the rows of the node's children
    /// (recursively).
    fn push_plugin_entry(
        &mut self,
        section: &crate::plugins::places::PluginSection,
        e: &crate::plugins::places::PluginEntry,
        indent: u8,
        places: &crate::plugins::places::Places,
    ) {
        let plugin = PluginRow {
            section: section.serial,
            plugin: section.plugin.clone(),
            tooltip: e.tooltip.clone(),
            icon: e.icon.clone(),
            color: e.color,
            color_dark: e.color_dark,
            node_type: e.node_type.clone(),
            container: e.container,
            has_children: e.has_children && !places.is_leaf(&e.path),
        };
        let row = Row {
            plugin: Some(std::sync::Arc::new(plugin)),
            indent,
            sub: indent > 0,
            ..plain_row(Section::Plugins, e.label.clone(), e.path.clone())
        };
        self.entries.push(Entry::Row(row));
        if !e.has_children || indent >= tree::MAX_DEPTH || !self.tree.is_node_expanded(&e.path) {
            return;
        }
        if !places.shows_children(&e.path) {
            self.unread_nodes.push(e.path.clone());
        }
        if let Some(children) = places.children(&e.path) {
            for child in children.iter() {
                self.push_plugin_entry(section, child, indent + 1, places);
            }
        }
    }

    /// Whether `section` is in the pane (shown and not empty).
    pub fn has_section(&self, section: Section) -> bool {
        self.entries.iter().any(|e| match e {
            Entry::Header(s) => *s == section,
            Entry::PluginHeader(..) => section == Section::Plugins,
            Entry::Row(_) => false,
        })
    }

    /// Collapses or expands `section`.
    pub fn toggle(&mut self, section: Section) {
        if !self.collapsed.remove(&section) {
            self.collapsed.insert(section);
        }
    }

    /// Collapses or expands the plugin section with serial `serial`.
    pub fn toggle_plugin(&mut self, serial: u32) {
        if !self.collapsed_plugins.remove(&serial) {
            self.collapsed_plugins.insert(serial);
        }
    }

    /// Whether `row` is visible (its section is not collapsed).
    pub fn row_visible(&self, row: &Row) -> bool {
        match &row.plugin {
            Some(p) => !self.collapsed_plugins.contains(&p.section),
            None => !self.collapsed.contains(&row.section),
        }
    }

    /// The rows that are visible (not in a collapsed section), in order.
    pub fn visible_rows(&self) -> impl Iterator<Item = &Row> {
        self.entries.iter().filter_map(|e| match e {
            Entry::Row(r) if self.row_visible(r) => Some(r),
            _ => None,
        })
    }

    /// Moves the keyboard highlight by `delta` rows (clamped); `None` jumps to the start (`false`) or end.
    pub fn move_focus(&mut self, delta: Option<isize>, end: bool) {
        let last = self.visible_rows().count().saturating_sub(1);
        let current = self.focus.unwrap_or(0) as isize;
        let next = match delta {
            Some(d) => (current + d).clamp(0, last as isize) as usize,
            None if end => last,
            None => 0,
        };
        self.focus = Some(next);
    }

    /// The path of the highlighted row.
    pub fn focused_row(&self) -> Option<&Row> {
        let focus = self.focus?;
        self.visible_rows().nth(focus)
    }
}

fn plain_row(section: Section, name: SharedString, path: PathBuf) -> Row {
    Row {
        section,
        name,
        path,
        indent: 0,
        dim: false,
        unreachable: false,
        network: None,
        file: false,
        sub: false,
        kind: None,
        plugin: None,
    }
}

fn folder_row(section: Section, path: PathBuf) -> Row {
    let name = crate::tabs::folder_title(&path).into_owned().into();
    plain_row(section, name, path)
}

/// Favorite folders, then favorite files (without the ones hidden in the navigation pane).
fn favorite_rows(settings: &Settings, case: PathCase) -> Vec<Row> {
    let shown = |p: &&String| !settings.hidden_places.is_hidden(PlaceList::Favorites, p, case);
    let files = settings.favorite_files.iter().filter(shown).map(|p| {
        let path = PathBuf::from(p);
        let name = path.file_name().map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned()).into();
        Row { file: true, ..plain_row(Section::Favorites, name, path) }
    });
    let folders = settings.favorites.iter().filter(shown).map(|p| folder_row(Section::Favorites, PathBuf::from(p)));
    folders.chain(files).chain(settings.favorite_nodes.iter().map(node_favorite_row)).collect()
}

/// A plugin's node among the favorites: its label, the icon of its type; a click opens it like the plugin's
/// `open` (a container in the list, any other node activated).
fn node_favorite_row(node: &filemar_core::places::FavoriteNode) -> Row {
    let path = PathBuf::from(&node.path);
    let plugin = filemar_core::virtual_folder::vfs_level(&path).map(|l| l.plugin.to_owned()).unwrap_or_default();
    let entry = PluginRow {
        section: 0,
        plugin,
        tooltip: SharedString::default(),
        icon: None,
        color: None,
        color_dark: None,
        node_type: Some(node.node_type.clone()),
        container: true,
        has_children: false,
    };
    Row { plugin: Some(std::sync::Arc::new(entry)), ..plain_row(Section::Favorites, node.label.clone().into(), path) }
}

/// The platform's locations of `group`.
fn location_rows(
    section: Section,
    group: LocationGroup,
    locations: &[Location],
    net: &crate::network::NetSnapshot,
) -> Vec<Row> {
    let drives = group == LocationGroup::Drives;
    // "This PC" leads the drives: all drives and mounted volumes as one folder.
    let this_pc =
        drives.then(|| plain_row(section, t("This PC").into(), PathBuf::from(filemar_core::virtual_folder::THIS_PC)));
    // The trash follows This PC (Nautilus and Dolphin list it with the places; Explorer's is on the desktop).
    let trash = drives.then(|| {
        let name = t(filemar_platform::current().capabilities().trash_name).into();
        plain_row(section, name, PathBuf::from(filemar_core::virtual_folder::TRASH))
    });
    // Network locations and drives come from the monitor once it has looked (drives mapped or plugged in later
    // included).
    let source = match group {
        LocationGroup::Network if net.ready => &net.locations[..],
        LocationGroup::Drives if net.ready => &net.drives[..],
        _ => locations,
    };
    let rows = this_pc.into_iter().chain(trash).chain(source.iter().filter(|l| l.group == group).map(|l| {
        let state = net.states.get(&l.path);
        let remembered = l.kind == LocationKind::NetworkDrive { connected: false };
        let connected = state.map_or(!remembered, |s| s.connected);
        let unreachable = state.is_some_and(|s| !s.reachable);
        Row {
            section,
            name: l.name.clone().into(),
            path: l.path.clone(),
            indent: l.indent,
            dim: !connected || unreachable,
            unreachable,
            network: (group == LocationGroup::Network).then(|| (connected, l.remote.clone())),
            file: false,
            sub: false,
            kind: Some(l.kind),
            plugin: None,
        }
    }));
    let mut rows: Vec<Row> = rows.collect();
    // Volumes that are not mounted follow the drives, grayed; a click mounts them.
    if drives {
        rows.extend(net.volumes.iter().map(|v| {
            let path = PathBuf::from(format!("{}{}", filemar_core::virtual_folder::MOUNT_PREFIX, v.device));
            Row { dim: true, ..plain_row(section, v.name.clone().into(), path) }
        }));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::{Section, Sidebar};
    use filemar_core::history::FolderList;
    use filemar_core::settings::Settings;

    #[test]
    fn collapsed_sections_hide_their_rows() {
        let mut settings = Settings::default();
        settings.pinned_folders.clear();
        settings.favorites.clear();
        let case = filemar_core::paths::PathCase::Sensitive;
        settings.favorites.add_folder("/a", case);
        settings.favorites.add_folder("/b", case);
        let mut side = Sidebar::default();
        let (net, pins, places) = (Default::default(), Default::default(), Default::default());
        let sources = super::Sources {
            locations: Some(&[]),
            net: &net,
            pins: &pins,
            bookmarks: None,
            places: &places,
            case: filemar_core::paths::PathCase::Sensitive,
        };
        side.sync(&settings, 0, &sources);
        // Two favorites, and "This PC" and the trash leading the drives.
        assert_eq!(side.visible_rows().count(), 4);
        side.toggle(Section::Favorites);
        assert_eq!(side.visible_rows().count(), 2);
    }

    #[test]
    fn keyboard_focus_stays_in_range() {
        let mut settings = Settings::default();
        settings.pinned_folders.clear();
        settings.favorites.clear();
        let case = filemar_core::paths::PathCase::Sensitive;
        settings.favorites.add_folder("/a", case);
        let mut side = Sidebar::default();
        let (net, pins, places) = (Default::default(), Default::default(), Default::default());
        let sources = super::Sources {
            locations: Some(&[]),
            net: &net,
            pins: &pins,
            bookmarks: None,
            places: &places,
            case: filemar_core::paths::PathCase::Sensitive,
        };
        side.sync(&settings, 0, &sources);
        side.move_focus(Some(5), false);
        assert_eq!(side.focus, Some(2));
        side.move_focus(Some(-5), false);
        assert_eq!(side.focus, Some(0));
        assert_eq!(side.focused_row().map(|r| r.path.as_path()), Some(std::path::Path::new("/a")));
    }
}
