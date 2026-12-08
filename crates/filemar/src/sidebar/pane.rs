//! The pane's state: the rows built from the settings, the locations and the network, the collapsed sections, the
//! keyboard focus, the folder tree and the width being dragged.

use super::cloud;
use super::row::{CloudAccount, Entry, NetLink, Row, RowKind, RowNetwork, RowState, Sources};
use super::servers;
use super::tree::Tree;
use filemar_core::navigation::FavoriteTarget;
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::settings::Settings;
use filemar_fs::path::{PathCase, Place};
use filemar_i18n::t;
use filemar_platform::{Location, LocationGroup, LocationKind, PlaceIcon};

use std::collections::HashSet;
use std::path::PathBuf;

/// Where a section's rows come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SectionSource {
    /// A list the user fills (favorites, tags, saved searches): it stays in the pane while empty, with a line that
    /// says how to fill it.
    UserList(UserList),
    /// The platform's locations of a group, which a section without any leaves out of the pane.
    Locations(LocationGroup),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserList {
    Favorites,
    Tags,
    SavedSearches,
}

impl SectionSource {
    fn of(section: Section) -> SectionSource {
        match section {
            Section::Favorites => SectionSource::UserList(UserList::Favorites),
            Section::Tags => SectionSource::UserList(UserList::Tags),
            Section::SavedSearches => SectionSource::UserList(UserList::SavedSearches),
            Section::QuickAccess => SectionSource::Locations(LocationGroup::User),
            Section::Cloud => SectionSource::Locations(LocationGroup::Cloud),
            Section::Drives => SectionSource::Locations(LocationGroup::Drives),
            Section::Network => SectionSource::Locations(LocationGroup::Network),
        }
    }
}

/// What the entries were built from: they are rebuilt when any of it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PaneInputs {
    /// The settings' version.
    settings: u64,
    /// Whether the locations were known.
    locations_known: bool,
    /// The network snapshot's version.
    network: u64,
    /// The folder tree's version.
    tree: u64,
    /// The rsync pairs' state (`Sources::sync_version`).
    sync: u64,
    /// The server connections' version.
    servers: u64,
}

#[derive(Default)]
pub(crate) struct Sidebar {
    collapsed: HashSet<Section>,
    /// Keyboard focus (F6): index of the highlighted row among the visible rows.
    focus: Option<usize>,
    /// What the entries were built from (`None`: not built yet).
    built: Option<PaneInputs>,
    entries: Vec<Entry>,
    /// The pane's width is being dragged.
    resizing: bool,
    /// Waiting for the locations (read in the background).
    waiting: bool,
    /// Expanded folders and their subfolders.
    tree: Tree,
    /// `Tree::expanded_version` of the folders the watcher was last given.
    watched_version: u64,
}

impl Sidebar {
    /// The headers, rows and empty lines, in the pane's order.
    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn is_collapsed(&self, section: Section) -> bool {
        self.collapsed.contains(&section)
    }

    /// The highlighted row among the visible rows (keyboard focus, F6).
    pub(crate) fn focus(&self) -> Option<usize> {
        self.focus
    }

    pub(crate) fn set_focus(&mut self, focus: Option<usize>) {
        self.focus = focus;
    }

    /// Expanded folders and their subfolders.
    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }

    pub(crate) fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// The pane's width is being dragged.
    pub(crate) fn resizing(&self) -> bool {
        self.resizing
    }

    pub(crate) fn set_resizing(&mut self, resizing: bool) {
        self.resizing = resizing;
    }

    /// Ends dragging the width; returns whether it was being dragged.
    pub(crate) fn take_resizing(&mut self) -> bool {
        std::mem::take(&mut self.resizing)
    }

    /// Starts waiting for the locations; false when it waits already.
    pub(crate) fn begin_waiting(&mut self) -> bool {
        !std::mem::replace(&mut self.waiting, true)
    }

    pub(crate) fn end_waiting(&mut self) {
        self.waiting = false;
    }

    /// The expanded folders to watch, when they changed since the watcher last got them.
    pub(crate) fn folders_to_watch(&mut self) -> Option<Vec<PathBuf>> {
        let expanded = self.tree.expanded_version();
        if self.watched_version == expanded {
            return None;
        }
        self.watched_version = expanded;
        Some(self.tree.watched())
    }

    /// Rebuilds the entries when the settings, the locations or the network changed.
    pub(crate) fn sync(&mut self, settings: &Settings, version: u64, sources: &Sources) {
        let Sources { locations, net, case, .. } = *sources;
        let inputs = PaneInputs {
            settings: version,
            locations_known: locations.is_some(),
            network: net.version,
            tree: self.tree.version(),
            sync: sources.sync_version,
            servers: filemar_remote::hub().version(),
        };
        if self.built == Some(inputs) {
            return;
        }
        self.built = Some(inputs);
        self.entries.clear();
        let layout = &settings.navigation.sidebar_sections;
        let home = std::env::home_dir();
        for section in layout.ordered() {
            if layout.is_hidden(section) {
                continue;
            }
            let source = SectionSource::of(section);
            let rows = match (source, locations) {
                (SectionSource::UserList(UserList::Favorites), _) => favorite_rows(settings, case),
                (SectionSource::UserList(UserList::Tags), _) => tag_rows(settings),
                (SectionSource::UserList(UserList::SavedSearches), _) => saved_search_rows(settings),
                (SectionSource::Locations(_), None) => Vec::new(),
                (SectionSource::Locations(group), Some(locations)) => {
                    let mut rows = location_rows(section, group, locations, net);
                    match group {
                        LocationGroup::Cloud => {
                            rows.extend(cloud::pair_rows(settings, sources));
                            rows = cloud::arrange(rows, settings, home.as_deref());
                        }
                        LocationGroup::Network => rows.extend(servers::rows(settings, net)),
                        _ => {}
                    }
                    rows
                }
            };
            self.push_section(section, source, rows);
        }
    }

    fn push_section(&mut self, section: Section, source: SectionSource, rows: Vec<Row>) {
        if rows.is_empty() {
            match source {
                SectionSource::UserList(_) => self.entries.extend([Entry::Header(section), Entry::Empty(section)]),
                SectionSource::Locations(_) => {}
            }
            return;
        }
        self.entries.push(Entry::Header(section));
        let mut all = Vec::with_capacity(rows.len());
        for row in rows {
            self.tree.push_rows(row, &mut all);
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

/// One row per tag, in tag list order.
fn tag_rows(settings: &Settings) -> Vec<Row> {
    let row = |d: &filemar_core::tags::TagDef| {
        Row::new(Section::Tags, d.name.to_string().into(), RowKind::Tag { id: d.id(), color: d.color })
    };
    settings.list.tags.iter().flatten().map(row).collect()
}

/// One row per saved search, in their order.
fn saved_search_rows(settings: &Settings) -> Vec<Row> {
    let row = |s: &filemar_fs::search::SavedSearch| {
        Row::new(Section::SavedSearches, s.name.clone().into(), RowKind::SavedSearch(s.id))
    };
    settings.search.saved_searches.iter().map(row).collect()
}

/// The favorite folders and files in their order (without the ones hidden in the navigation pane).
fn favorite_rows(settings: &Settings, case: PathCase) -> Vec<Row> {
    let row = |f: &filemar_core::navigation::Favorite| match f.target() {
        FavoriteTarget::Folder(place) => {
            let name = filemar_ui_base::place_label::PlaceLabel::label(place, &settings.search.saved_searches);
            let kind = RowKind::Place { place: place.clone(), icon: None };
            Row::new(Section::Favorites, name.into_owned().into(), kind)
        }
        FavoriteTarget::File(path) => {
            let name = path.name().map_or_else(|| path.to_string(), |n| n.into_owned());
            Row::new(Section::Favorites, name.into(), RowKind::File(path.clone()))
        }
    };
    settings.navigation.favorites.shown(case).map(row).collect()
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
    let this_pc = drives.then(|| {
        let kind = RowKind::Place { place: Place::ThisPc, icon: Some(PlaceIcon::ThisPc) };
        Row::new(section, t("common.this_pc").into(), kind)
    });
    // The trash follows This PC (Nautilus and Dolphin list it with the places; Explorer's is on the desktop).
    let trash = drives.then(|| {
        let name = t(filemar_platform::current().capabilities().trash_name.label()).into();
        Row::new(section, name, RowKind::Place { place: Place::Trash, icon: Some(PlaceIcon::Trash) })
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
        let connected = state.map_or(!remembered, |s| s.connected());
        let unreachable = state.is_some_and(|s| !s.reachable());
        Row {
            section,
            name: l.label().into_owned().into(),
            indent: l.indent,
            state: RowState {
                dim: !connected || unreachable,
                unreachable,
                network: (group == LocationGroup::Network)
                    .then(|| RowNetwork { link: NetLink::of(connected), source: l.network.clone().map(Box::new) }),
            },
            kind: match (l.kind, &l.cloud) {
                (LocationKind::Cloud(provider), Some(entry)) => RowKind::Cloud {
                    folder: l.path.clone(),
                    account: Box::new(CloudAccount { provider, id: entry.id.clone(), account: entry.account.clone() }),
                },
                (kind, _) => RowKind::Place {
                    place: Place::Folder(l.path.clone()),
                    // A remembered drive the monitor found connected shows as connected.
                    icon: PlaceIcon::of(match kind {
                        LocationKind::NetworkDrive { .. } => LocationKind::NetworkDrive { connected },
                        kind => kind,
                    }),
                },
            },
        }
    }));
    let mut rows: Vec<Row> = rows.collect();
    // Volumes that are not mounted follow the drives, grayed; a click mounts them.
    if drives {
        let unmounted = |v: &filemar_platform::Volume| {
            Row::new(section, v.name.clone().into(), RowKind::Mount(v.device.clone())).dimmed()
        };
        rows.extend(net.volumes.iter().map(unmounted));
    }
    rows
}
