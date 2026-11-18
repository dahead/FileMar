//! The navigation pane on the left: the favorites and the platform's locations (user folders, cloud folders,
//! drives, network), grouped under headers that collapse with a
//! click; the user orders the sections and hides the unwanted ones (settings, header menu). The shown folder is
//! highlighted; click opens, middle click opens in a new tab, the context menu has the rest; folders expand into a
//! tree of their subfolders (`tree.rs`). Its width is
//! resizable and saved with the window's session. The rows are built once per change (settings, locations), the
//! window draws them (`app/sidebar.rs`).

mod cloud;
mod tree;

pub use cloud::CloudTag;
pub use tree::Tree;

use filemar_core::i18n::t;
use filemar_core::paths::PathCase;
use filemar_core::settings::Settings;
use filemar_platform::{Location, LocationGroup, LocationKind, PlaceIcon};
use gpui::SharedString;
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum SideAction {
    Go(PathBuf),
    GoNewTab(PathBuf),
    NewWindow(PathBuf),
    /// A folder becomes a favorite.
    AddFavorite(PathBuf),
    /// A favorite folder or file stops being one.
    RemoveFavorite(PathBuf),
    /// A favorite file: open it, show it in its folder.
    OpenFile(PathBuf),
    ShowInFolder(PathBuf),
    /// Move a section up (-1) or down (1) among the shown ones.
    MoveSection(Section, isize),
    /// Show (false) or hide (true) a section.
    HideSection(Section, bool),
    /// Open the settings page that manages the section's list (Favorites).
    Manage(Section),
    /// Connect a remembered network drive (path, share).
    Reconnect(PathBuf, String),
    /// Disconnect a network drive or unmount a network mount.
    Disconnect(PathBuf),
    /// Leave a cloud account or entry out of the navigation pane.
    HideCloud(filemar_core::cloud::CloudId),
    /// Read the sync clients' folders again.
    RefreshCloud,
    /// Open "Connect to server" for a remembered server (address, user).
    ConnectServer(String, String),
    /// Forget a remembered server (its address).
    ForgetServer(String),
    /// rsync pairs (by id): run, edit, remove (asks first); a new one.
    SyncPair(String),
    EditPair(String),
    RemovePair(String),
    NewPair,
}

/// A section of the pane (order and visibility are settings).
pub use filemar_core::sidebar::SidebarSection as Section;

/// The platform's location group listed in `section` (`None` for the favorites).
fn location_group(section: Section) -> Option<LocationGroup> {
    Some(match section {
        Section::Favorites | Section::Tags => return None,
        Section::QuickAccess => LocationGroup::User,
        Section::Cloud => LocationGroup::Cloud,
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
    /// A tag (the Tags section): its color; the row shows the items carrying it.
    pub tag: Option<filemar_core::folder_colors::Rgb>,
    /// The kind of place, which picks the icon (`None`: a plain folder or a file).
    pub place: Option<PlaceIcon>,
    /// A cloud folder or rsync pair: provider, account.
    pub cloud: Option<Box<CloudTag>>,
}

/// A header or a row of the pane.
#[derive(Clone, Debug)]
pub enum Entry {
    Header(Section),
    Row(Row),
}

/// See [`Sidebar::built`].
type BuiltFrom = (u64, bool, u64, u64, u64);

/// What the pane's rows are built from besides the settings.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    /// The locations read at start (`None` while they are read).
    pub locations: Option<&'a [Location]>,
    pub net: &'a std::sync::Arc<crate::network::NetSnapshot>,
    pub case: PathCase,
    /// The rsync pairs' last runs (session).
    pub runs: &'a std::collections::BTreeMap<String, filemar_core::cloud::SyncRun>,
}

#[derive(Default)]
pub struct Sidebar {
    pub collapsed: HashSet<Section>,
    /// Keyboard focus (F6): index of the highlighted row among the visible rows.
    pub focus: Option<usize>,
    /// What the entries were built from: settings version, whether the locations were known, the network
    /// snapshot's version, the tree's version and the rsync pairs' state (`sync::version`).
    built: Option<BuiltFrom>,
    pub entries: Vec<Entry>,
    /// The pane's width is being dragged.
    pub resizing: bool,
    /// Waiting for the locations (read in the background).
    pub waiting: bool,
    /// Expanded folders and their subfolders.
    pub tree: Tree,
    /// [`Tree::expanded_version`] of the folders the watcher was last given.
    pub watched_version: u64,
}

impl Sidebar {
    /// Rebuilds the entries when the settings, the locations or the network changed.
    pub fn sync(&mut self, settings: &Settings, version: u64, sources: &Sources) {
        let Sources { locations, net, case, .. } = *sources;
        let key = (version, locations.is_some(), net.version, self.tree.version, crate::sync::version());
        if self.built == Some(key) {
            return;
        }
        self.built = Some(key);
        self.entries.clear();
        let layout = &settings.sidebar_sections;
        let home = std::env::home_dir();
        for section in layout.ordered() {
            if layout.is_hidden(section) {
                continue;
            }
            let rows = match (section, locations, location_group(section)) {
                (Section::Favorites, ..) => favorite_rows(settings, case),
                (Section::Tags, ..) => tag_rows(settings),
                (Section::Cloud, Some(locations), Some(group)) => {
                    let mut rows = location_rows(section, group, locations, net);
                    rows.extend(cloud::pair_rows(settings, sources));
                    cloud::arrange(rows, settings, home.as_deref())
                }
                (Section::Network, Some(locations), Some(group)) => {
                    let mut rows = location_rows(section, group, locations, net);
                    rows.extend(server_rows(settings, net));
                    rows
                }
                (_, Some(locations), Some(group)) => location_rows(section, group, locations, net),
                _ => Vec::new(),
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

    /// Whether `section` is in the pane (shown and not empty).
    pub fn has_section(&self, section: Section) -> bool {
        self.entries.iter().any(|e| matches!(e, Entry::Header(s) if *s == section))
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
        tag: None,
        place: None,
        cloud: None,
    }
}

/// One row per tag, in tag list order.
fn tag_rows(settings: &Settings) -> Vec<Row> {
    let defs = settings.tags.as_deref().unwrap_or_default();
    let row = |d: &filemar_core::tags::TagDef| {
        let path = filemar_core::virtual_folder::tag_path(&d.name);
        Row { tag: Some(d.color), ..plain_row(Section::Tags, d.name.clone().into(), path) }
    };
    defs.iter().map(row).collect()
}

fn folder_row(section: Section, path: PathBuf) -> Row {
    let name = crate::tabs::folder_title(&path).into_owned().into();
    plain_row(section, name, path)
}

/// The favorite folders and files in their order (without the ones hidden in the navigation pane).
fn favorite_rows(settings: &Settings, case: PathCase) -> Vec<Row> {
    let hidden = &settings.hidden_favorites;
    let shown = |f: &&filemar_core::places::Favorite| !filemar_core::places::is_hidden(hidden, f.path(), case);
    let row = |f: &filemar_core::places::Favorite| {
        let path = PathBuf::from(f.path());
        if !f.is_file() {
            return folder_row(Section::Favorites, path);
        }
        let name = path.file_name().map_or_else(|| f.path().to_owned(), |n| n.to_string_lossy().into_owned());
        Row { file: true, ..plain_row(Section::Favorites, name.into(), path) }
    };
    settings.favorites.iter().filter(shown).map(row).collect()
}

/// Servers "Connect to server" remembers that are not connected: dimmed; a click connects them.
fn server_rows(settings: &Settings, net: &crate::network::NetSnapshot) -> Vec<Row> {
    use filemar_core::cloud::server::ServerAddress;
    let connected = |a: &ServerAddress| {
        let (key, unc) = (a.mount_key(), a.unc().map(|u| u.to_lowercase()));
        net.locations.iter().filter_map(|l| l.remote.as_deref()).any(|r| {
            let r = r.to_lowercase();
            r == key || Some(&r) == unc.as_ref()
        })
    };
    let rows = settings.cloud.servers.iter().filter_map(|server| {
        let address = ServerAddress::parse(&server.address).ok()?;
        if connected(&address) {
            return None;
        }
        let path = PathBuf::from(format!("{}{}", filemar_core::virtual_folder::SERVER_PREFIX, server.address));
        let row = plain_row(Section::Network, address.title().into(), path);
        Some(Row { dim: true, place: Some(PlaceIcon::NetworkDriveOff), ..row })
    });
    rows.collect()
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
    let this_pc = drives.then(|| Row {
        place: Some(PlaceIcon::ThisPc),
        ..plain_row(section, t("common.this_pc").into(), PathBuf::from(filemar_core::virtual_folder::THIS_PC))
    });
    // The trash follows This PC (Nautilus and Dolphin list it with the places; Explorer's is on the desktop).
    let trash = drives.then(|| {
        let name = t(filemar_platform::current().capabilities().trash_name).into();
        Row {
            place: Some(PlaceIcon::Trash),
            ..plain_row(section, name, PathBuf::from(filemar_core::virtual_folder::TRASH))
        }
    });
    // Network locations and drives come from the monitor once it has looked (drives mapped or plugged in later
    // included).
    let source = match group {
        LocationGroup::Network if net.ready => &net.locations[..],
        LocationGroup::Drives if net.ready => &net.drives[..],
        LocationGroup::Cloud if net.ready => &net.cloud[..],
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
            tag: None,
            // A remembered drive the monitor found connected shows as connected.
            place: PlaceIcon::of(match l.kind {
                LocationKind::NetworkDrive { .. } => LocationKind::NetworkDrive { connected },
                kind => kind,
            }),
            cloud: match (l.kind, &l.cloud) {
                (LocationKind::Cloud(provider), Some(id)) => {
                    Some(Box::new(CloudTag { provider, id: id.clone(), account: l.remote.clone(), pair: None }))
                }
                _ => None,
            },
        }
    }));
    let mut rows: Vec<Row> = rows.collect();
    // Volumes that are not mounted follow the drives, grayed; a click mounts them.
    if drives {
        rows.extend(net.volumes.iter().map(|v| {
            let path = PathBuf::from(format!("{}{}", filemar_core::virtual_folder::MOUNT_PREFIX, v.device));
            Row { dim: true, place: Some(PlaceIcon::FixedDrive), ..plain_row(section, v.name.clone().into(), path) }
        }));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::{Section, Sidebar};
    use filemar_core::places::Favorite;
    use filemar_core::settings::Settings;

    #[test]
    fn collapsed_sections_hide_their_rows() {
        let settings = Settings {
            favorites: vec![Favorite::new("/a", false), Favorite::new("/b.txt", true)],
            ..Default::default()
        };
        let mut side = Sidebar::default();
        let net = Default::default();
        let runs = Default::default();
        let sources = super::Sources {
            locations: Some(&[]),
            net: &net,
            case: filemar_core::paths::PathCase::Sensitive,
            runs: &runs,
        };
        side.sync(&settings, 0, &sources);
        // A favorite folder and a favorite file, and "This PC" and the trash leading the drives.
        assert_eq!(side.visible_rows().count(), 4);
        assert!(side.visible_rows().nth(1).is_some_and(|r| r.file));
        side.toggle(Section::Favorites);
        assert_eq!(side.visible_rows().count(), 2);
    }

    #[test]
    fn keyboard_focus_stays_in_range() {
        let settings = Settings { favorites: vec![Favorite::new("/a", false)], ..Default::default() };
        let mut side = Sidebar::default();
        let net = Default::default();
        let runs = Default::default();
        let sources = super::Sources {
            locations: Some(&[]),
            net: &net,
            case: filemar_core::paths::PathCase::Sensitive,
            runs: &runs,
        };
        side.sync(&settings, 0, &sources);
        side.move_focus(Some(5), false);
        assert_eq!(side.focus, Some(2));
        side.move_focus(Some(-5), false);
        assert_eq!(side.focus, Some(0));
        assert_eq!(side.focused_row().map(|r| r.path.as_path()), Some(std::path::Path::new("/a")));
    }
}
