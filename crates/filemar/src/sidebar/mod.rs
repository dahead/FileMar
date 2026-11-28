//! The navigation pane on the left: the favorites and the platform's locations (user folders, cloud folders,
//! drives, network), grouped under headers that collapse with a
//! click; the user orders the sections and hides the unwanted ones (settings, header menu). The shown folder is
//! highlighted; click opens, middle click opens in a new tab, the context menu has the rest; folders expand into a
//! tree of their subfolders (`tree.rs`). Its width is
//! resizable and saved with the window's session. The rows are built once per change (settings, locations), the
//! window draws them (`app/sidebar.rs`).
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

mod cloud;
mod servers;
mod tree;

pub(crate) use cloud::CloudTag;
pub(crate) use tree::Tree;

use filemar_core::settings::Settings;
use filemar_fs::path::PathCase;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_platform::{Location, LocationGroup, LocationKind, PlaceIcon};
use gpui::SharedString;
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(crate) enum SideAction {
    Go(PathBuf),
    GoNewTab(PathBuf),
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
    /// Mount the volume of a row that is not mounted (its device), then show it.
    Mount(String),
    /// Connect a remembered server's row (its address): at once with a known login, else through "Connect to
    /// server".
    ConnectRemembered(String),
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
pub(crate) use filemar_core::navigation::SidebarSection as Section;

/// The platform's location group listed in `section` (`None` for the favorites).
fn location_group(section: Section) -> Option<LocationGroup> {
    Some(match section {
        Section::Favorites | Section::Tags | Section::SavedSearches => return None,
        Section::QuickAccess => LocationGroup::User,
        Section::Cloud => LocationGroup::Cloud,
        Section::Drives => LocationGroup::Drives,
        Section::Network => LocationGroup::Network,
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) section: Section,
    pub(crate) name: SharedString,
    pub(crate) path: PathBuf,
    pub(crate) indent: u8,
    /// Grayed out (disconnected network drive, unreachable location).
    pub(crate) dim: bool,
    /// A network location that did not answer (red mark).
    pub(crate) unreachable: bool,
    /// Network locations: whether connected, and the share (`\\\\server\\share`).
    pub(crate) network: Option<(bool, Option<String>)>,
    /// A favorite file (opens with its application; no drop target).
    pub(crate) file: bool,
    /// A subfolder shown by expanding a row (the folder tree), not an entry of the section itself.
    pub(crate) sub: bool,
    /// A tag (the Tags section): its color; the row shows the items carrying it.
    pub(crate) tag: Option<filemar_core::folder_colors::Rgb>,
    /// A saved search (its section): the row shows its results.
    pub(crate) saved_search: bool,
    /// The kind of place, which picks the icon (`None`: a plain folder or a file).
    pub(crate) place: Option<PlaceIcon>,
    /// A cloud folder or rsync pair: provider, account.
    pub(crate) cloud: Option<Box<CloudTag>>,
    /// What a click does instead of showing a place (a volume to mount, a server to connect); the row's path is
    /// then only its key in the pane.
    pub(crate) action: Option<RowAction>,
}

/// Start of the path of a row that mounts a volume (`::Mount:/dev/sdb1`): only the row's key in the pane, never shown
/// or navigated to.
const MOUNT_KEY: &str = "::Mount:";

/// Start of the path of a row that connects a remembered server (`::Server:smb://nas/data`), like [`MOUNT_KEY`].
pub(super) const SERVER_KEY: &str = "::Server:";

/// A row that stands for an action instead of a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowAction {
    /// A volume that is not mounted (its device): mount it.
    Mount(String),
    /// A remembered server that is not connected (its address): connect it.
    Connect(String),
}

impl Row {
    /// No folder of the file system: a virtual folder (This PC, the trash, a tag, a saved search) or an action.
    pub(crate) fn is_virtual(&self) -> bool {
        self.action.is_some() || crate::archive::kind_of(&self.path).is_virtual()
    }

    /// What a click (or Open) on the row does: its action, open its file, or show its folder.
    pub(crate) fn open_action(&self) -> SideAction {
        match &self.action {
            Some(RowAction::Mount(device)) => SideAction::Mount(device.clone()),
            Some(RowAction::Connect(address)) => SideAction::ConnectRemembered(address.clone()),
            None if self.file => SideAction::OpenFile(self.path.clone()),
            None => SideAction::Go(self.path.clone()),
        }
    }
}

/// A header or a row of the pane.
#[derive(Clone, Debug)]
pub(crate) enum Entry {
    Header(Section),
    Row(Row),
    /// The line of a list the user fills (favorites, tags, saved searches) while it is empty.
    Empty(Section),
}

/// See [`Sidebar::built`].
type BuiltFrom = (u64, bool, u64, u64, u64, u64);

/// What the pane's rows are built from besides the settings.
#[derive(Clone, Copy)]
pub(crate) struct Sources<'a> {
    /// The locations read at start (`None` while they are read).
    pub(crate) locations: Option<&'a [Location]>,
    pub(crate) net: &'a std::sync::Arc<crate::network::NetSnapshot>,
    pub(crate) case: PathCase,
    /// The rsync pairs' last runs (session).
    pub(crate) runs: &'a std::collections::BTreeMap<String, filemar_core::cloud::SyncRun>,
}

#[derive(Default)]
pub(crate) struct Sidebar {
    pub(crate) collapsed: HashSet<Section>,
    /// Keyboard focus (F6): index of the highlighted row among the visible rows.
    pub(crate) focus: Option<usize>,
    /// What the entries were built from: settings version, whether the locations were known, the network
    /// snapshot's version, the tree's version and the rsync pairs' state (`sync::version`).
    built: Option<BuiltFrom>,
    pub(crate) entries: Vec<Entry>,
    /// The pane's width is being dragged.
    pub(crate) resizing: bool,
    /// Waiting for the locations (read in the background).
    pub(crate) waiting: bool,
    /// Expanded folders and their subfolders.
    pub(crate) tree: Tree,
    /// [`Tree::expanded_version`] of the folders the watcher was last given.
    pub(crate) watched_version: u64,
}

impl Sidebar {
    /// Rebuilds the entries when the settings, the locations or the network changed.
    pub(crate) fn sync(&mut self, settings: &Settings, version: u64, sources: &Sources) {
        let Sources { locations, net, case, .. } = *sources;
        let servers = filemar_remote::hub().version();
        let key = (version, locations.is_some(), net.version, self.tree.version, crate::sync::version(), servers);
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
                (Section::SavedSearches, ..) => saved_search_rows(settings),
                (Section::Cloud, Some(locations), Some(group)) => {
                    let mut rows = location_rows(section, group, locations, net);
                    rows.extend(cloud::pair_rows(settings, sources));
                    cloud::arrange(rows, settings, home.as_deref())
                }
                (Section::Network, Some(locations), Some(group)) => {
                    let mut rows = location_rows(section, group, locations, net);
                    rows.extend(servers::rows(settings, net));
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
            // The lists the user fills stay in the pane while empty, with a line that says how to fill them.
            if matches!(section, Section::Favorites | Section::Tags | Section::SavedSearches) {
                self.entries.extend([Entry::Header(section), Entry::Empty(section)]);
            }
            return;
        }
        self.entries.push(Entry::Header(section));
        let mut all = Vec::with_capacity(rows.len());
        for row in rows {
            self.push_tree(row, &mut all);
        }
        self.entries.extend(all.into_iter().map(Entry::Row));
    }

    /// Whether `section` is in the pane (shown, and not empty unless it is a list the user fills).
    pub(crate) fn has_section(&self, section: Section) -> bool {
        self.entries.iter().any(|e| matches!(e, Entry::Header(s) if *s == section))
    }

    /// Collapses or expands `section`.
    pub(crate) fn toggle(&mut self, section: Section) {
        if !self.collapsed.remove(&section) {
            self.collapsed.insert(section);
        }
    }

    /// The rows that are visible (not in a collapsed section), in order.
    pub(crate) fn visible_rows(&self) -> impl Iterator<Item = &Row> {
        self.entries.iter().filter_map(|e| match e {
            Entry::Row(r) if !self.collapsed.contains(&r.section) => Some(r),
            _ => None,
        })
    }

    /// Moves the keyboard highlight; `page` rows for Page Up / Page Down.
    pub(crate) fn move_focus(&mut self, mv: crate::widgets::cursor::Move, page: usize) {
        let rows = crate::widgets::cursor::Rows::new(self.visible_rows().count(), page);
        if let Some(next) = rows.step(self.focus, mv) {
            self.focus = Some(next);
        }
    }

    /// The path of the highlighted row.
    pub(crate) fn focused_row(&self) -> Option<&Row> {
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
        saved_search: false,
        place: None,
        cloud: None,
        action: None,
    }
}

/// One row per tag, in tag list order.
fn tag_rows(settings: &Settings) -> Vec<Row> {
    let defs = settings.tags.as_deref().unwrap_or_default();
    let row = |d: &filemar_core::tags::TagDef| {
        let path = Place::tag(&d.name).into_path();
        Row { tag: Some(d.color), ..plain_row(Section::Tags, d.name.clone().into(), path) }
    };
    defs.iter().map(row).collect()
}

/// One row per saved search, in their order.
fn saved_search_rows(settings: &Settings) -> Vec<Row> {
    let row = |s: &filemar_fs::search::SavedSearch| {
        let path = Place::saved_search(&s.name).into_path();
        Row { saved_search: true, ..plain_row(Section::SavedSearches, s.name.clone().into(), path) }
    };
    settings.saved_searches.iter().map(row).collect()
}

fn folder_row(section: Section, path: PathBuf) -> Row {
    let name = crate::format::folder_title(&path).into_owned().into();
    plain_row(section, name, path)
}

/// The favorite folders and files in their order (without the ones hidden in the navigation pane).
fn favorite_rows(settings: &Settings, case: PathCase) -> Vec<Row> {
    let hidden = &settings.hidden_favorites;
    let shown = |f: &&filemar_core::navigation::Favorite| !filemar_core::navigation::is_hidden(hidden, f.path(), case);
    let row = |f: &filemar_core::navigation::Favorite| {
        let path = PathBuf::from(f.path());
        if !f.is_file() {
            return folder_row(Section::Favorites, path);
        }
        let name = path.file_name().map_or_else(|| f.path().to_owned(), |n| n.to_string_lossy().into_owned());
        Row { file: true, ..plain_row(Section::Favorites, name.into(), path) }
    };
    settings.favorites.iter().filter(shown).map(row).collect()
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
        ..plain_row(section, t("common.this_pc").into(), Place::this_pc().into_path())
    });
    // The trash follows This PC (Nautilus and Dolphin list it with the places; Explorer's is on the desktop).
    let trash = drives.then(|| {
        let name = t(filemar_platform::current().capabilities().trash_name).into();
        Row { place: Some(PlaceIcon::Trash), ..plain_row(section, name, Place::trash().into_path()) }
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
            saved_search: false,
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
            action: None,
        }
    }));
    let mut rows: Vec<Row> = rows.collect();
    // Volumes that are not mounted follow the drives, grayed; a click mounts them.
    if drives {
        rows.extend(net.volumes.iter().map(|v| {
            let path = PathBuf::from(format!("{}{}", MOUNT_KEY, v.device));
            let action = Some(RowAction::Mount(v.device.clone()));
            Row {
                dim: true,
                place: Some(PlaceIcon::FixedDrive),
                action,
                ..plain_row(section, v.name.clone().into(), path)
            }
        }));
    }
    rows
}
