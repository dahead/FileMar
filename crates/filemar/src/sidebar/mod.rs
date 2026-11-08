//! The navigation pane on the left: pinned folders, favorites and the platform's locations (user folders, cloud
//! folders, bookmarks, drives, network), grouped under headers that collapse with a click. The shown folder is
//! highlighted; click opens, middle click opens in a new tab, the context menu has the rest; folders expand into a
//! tree of their subfolders (`tree.rs`). Its width is
//! resizable and saved with the window's session. The rows are built once per change (settings, locations), the
//! window draws them (`app/sidebar.rs`).

mod tree;

pub use tree::{Tree, read_subfolders};

use filemar_core::i18n::t;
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
    /// Connect a remembered network drive (path, share).
    Reconnect(PathBuf, String),
    /// Disconnect a network drive or unmount a network mount.
    Disconnect(PathBuf),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Section {
    Pinned,
    Favorites,
    Group(LocationGroup),
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Pinned => t("Pinned"),
            Section::Favorites => t("Favorites"),
            Section::Group(LocationGroup::User) => t("Quick access"),
            Section::Group(LocationGroup::Cloud) => t("Cloud"),
            Section::Group(LocationGroup::Bookmarks) => t("Bookmarks"),
            Section::Group(LocationGroup::Drives) => t("Drives"),
            Section::Group(LocationGroup::Network) => t("Network"),
        }
    }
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
}

/// A header or a row of the pane.
#[derive(Clone, Debug)]
pub enum Entry {
    Header(Section),
    Row(Row),
}

#[derive(Default)]
pub struct Sidebar {
    pub collapsed: HashSet<Section>,
    /// Keyboard focus (F6): index of the highlighted row among the visible rows.
    pub focus: Option<usize>,
    /// What the entries were built from: settings version, whether the locations were known, the network
    /// monitor's snapshot and the tree's version.
    built: Option<(u64, bool, usize, u64)>,
    pub entries: Vec<Entry>,
    /// The pane's width is being dragged.
    pub resizing: bool,
    /// Waiting for the locations (read in the background).
    pub waiting: bool,
    /// Expanded folders and their subfolders.
    pub tree: Tree,
}

impl Sidebar {
    /// Rebuilds the entries when the settings or the locations changed.
    pub fn sync(
        &mut self,
        settings: &Settings,
        version: u64,
        locations: Option<&[Location]>,
        net: &std::sync::Arc<crate::network::NetSnapshot>,
    ) {
        let key = (version, locations.is_some(), std::sync::Arc::as_ptr(net) as usize, self.tree.version);
        if self.built == Some(key) {
            return;
        }
        self.built = Some(key);
        self.entries.clear();
        let folder_row = |section, p: &String| {
            let path = PathBuf::from(p);
            let name = crate::tabs::folder_title(&path).into_owned().into();
            Row { section, name, path, indent: 0, dim: false, unreachable: false, network: None, file: false }
        };
        let pinned: Vec<Row> = settings.pinned_folders.iter().map(|p| folder_row(Section::Pinned, p)).collect();
        self.push_section(Section::Pinned, pinned);
        let files = settings.favorite_files.iter().map(|p| {
            let path = PathBuf::from(p);
            let name = path.file_name().map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned()).into();
            Row {
                section: Section::Favorites,
                name,
                path,
                indent: 0,
                dim: false,
                unreachable: false,
                network: None,
                file: true,
            }
        });
        let favorites: Vec<Row> =
            settings.favorites.iter().map(|p| folder_row(Section::Favorites, p)).chain(files).collect();
        self.push_section(Section::Favorites, favorites);
        let Some(locations) = locations else { return };
        for group in [
            LocationGroup::User,
            LocationGroup::Cloud,
            LocationGroup::Bookmarks,
            LocationGroup::Drives,
            LocationGroup::Network,
        ] {
            let section = Section::Group(group);
            // "This PC" leads the drives: all drives and mounted volumes as one folder.
            let this_pc = (group == LocationGroup::Drives).then(|| Row {
                section,
                name: t("This PC").into(),
                path: PathBuf::from(filemar_core::virtual_folder::THIS_PC),
                indent: 0,
                dim: false,
                unreachable: false,
                network: None,
                file: false,
            });
            // The trash follows This PC (Nautilus and Dolphin list it with the places; Explorer's is on the desktop).
            let trash = (group == LocationGroup::Drives).then(|| Row {
                section,
                name: t(filemar_platform::current().capabilities().trash_name).into(),
                path: PathBuf::from(filemar_core::virtual_folder::TRASH),
                indent: 0,
                dim: false,
                unreachable: false,
                network: None,
                file: false,
            });
            // Network locations and drives come from the monitor once it has looked (drives mapped or plugged in
            // later included).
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
                }
            }));
            let mut rows: Vec<Row> = rows.collect();
            // Volumes that are not mounted follow the drives, grayed; a click mounts them.
            if group == LocationGroup::Drives {
                rows.extend(net.volumes.iter().map(|v| Row {
                    section,
                    name: v.name.clone().into(),
                    path: PathBuf::from(format!("{}{}", filemar_core::virtual_folder::MOUNT_PREFIX, v.device)),
                    indent: 0,
                    dim: true,
                    unreachable: false,
                    network: None,
                    file: false,
                }));
            }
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

    /// Collapses or expands `section`.
    pub fn toggle(&mut self, section: Section) {
        if !self.collapsed.remove(&section) {
            self.collapsed.insert(section);
        }
    }

    /// The rows that are visible (not in a collapsed section), in order.
    pub fn visible_rows(&self) -> impl Iterator<Item = &Row> {
        self.entries.iter().filter_map(|e| match e {
            Entry::Row(r) if !self.collapsed.contains(&r.section) => Some(r),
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
        side.sync(&settings, 0, Some(&[]), &Default::default());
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
        side.sync(&settings, 0, Some(&[]), &Default::default());
        side.move_focus(Some(5), false);
        assert_eq!(side.focus, Some(2));
        side.move_focus(Some(-5), false);
        assert_eq!(side.focus, Some(0));
        assert_eq!(side.focused_row().map(|r| r.path.as_path()), Some(std::path::Path::new("/a")));
    }
}
