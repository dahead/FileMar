//! The pane's state: the rows built from the settings, the locations and the network, the collapsed sections, the
//! keyboard focus, the folder tree and the width being dragged.

use super::cloud;
use super::row::{CloudTag, Entry, Row, RowAction, RowState, Sources, action_row, plain_row};
use super::servers;
use super::tree::Tree;
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::settings::Settings;
use filemar_fs::path::{PathCase, Place};
use filemar_fs::tags::TagName;
use filemar_i18n::t;
use filemar_platform::{Location, LocationGroup, LocationKind, PlaceIcon};

use std::collections::HashSet;
use std::path::PathBuf;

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

/// See [`Sidebar::built`].
type BuiltFrom = (u64, bool, u64, u64, u64, u64);

#[derive(Default)]
pub(crate) struct Sidebar {
    collapsed: HashSet<Section>,
    /// Keyboard focus (F6): index of the highlighted row among the visible rows.
    focus: Option<usize>,
    /// What the entries were built from: settings version, whether the locations were known, the network
    /// snapshot's version, the tree's version and the rsync pairs' state (`Sources::sync_version`).
    built: Option<BuiltFrom>,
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
        let servers = filemar_remote::hub().version();
        let key = (version, locations.is_some(), net.version, self.tree.version(), sources.sync_version, servers);
        if self.built == Some(key) {
            return;
        }
        self.built = Some(key);
        self.entries.clear();
        let layout = &settings.navigation.sidebar_sections;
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
    let defs = settings.list.tags.as_deref().unwrap_or_default();
    // A tag whose stored name is no valid tag name has no view.
    let row = |d: &filemar_core::tags::TagDef| {
        let path = Place::Tag(TagName::parse(&d.name).ok()?.into()).to_path();
        Some(Row { tag: Some(d.color), ..plain_row(Section::Tags, d.name.clone().into(), path) })
    };
    defs.iter().filter_map(row).collect()
}

/// One row per saved search, in their order.
fn saved_search_rows(settings: &Settings) -> Vec<Row> {
    let row = |s: &filemar_fs::search::SavedSearch| {
        let path = Place::SavedSearch(s.id).to_path();
        Row { saved_search: true, ..plain_row(Section::SavedSearches, s.name.clone().into(), path) }
    };
    settings.search.saved_searches.iter().map(row).collect()
}

fn folder_row(section: Section, path: PathBuf, settings: &Settings) -> Row {
    let name = filemar_ui_base::format::folder_title(&path, &settings.search.saved_searches).into_owned().into();
    plain_row(section, name, path)
}

/// The favorite folders and files in their order (without the ones hidden in the navigation pane).
fn favorite_rows(settings: &Settings, case: PathCase) -> Vec<Row> {
    let hidden = &settings.navigation.hidden_favorites;
    let shown = |f: &&filemar_core::navigation::Favorite| !filemar_core::navigation::is_hidden(hidden, f.path(), case);
    let row = |f: &filemar_core::navigation::Favorite| {
        let path = PathBuf::from(f.path());
        if !f.is_file() {
            return folder_row(Section::Favorites, path, settings);
        }
        let name = path.file_name().map_or_else(|| f.path().to_owned(), |n| n.to_string_lossy().into_owned());
        Row { file: true, ..plain_row(Section::Favorites, name.into(), path) }
    };
    settings.navigation.favorites.iter().filter(shown).map(row).collect()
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
        ..plain_row(section, t("common.this_pc").into(), Place::ThisPc.to_path())
    });
    // The trash follows This PC (Nautilus and Dolphin list it with the places; Explorer's is on the desktop).
    let trash = drives.then(|| {
        let name = t(filemar_platform::current().capabilities().trash_name).into();
        Row { place: Some(PlaceIcon::Trash), ..plain_row(section, name, Place::Trash.to_path()) }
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
            state: RowState {
                dim: !connected || unreachable,
                unreachable,
                network: (group == LocationGroup::Network).then(|| (connected, l.remote.clone())),
            },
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
            let row = action_row(section, v.name.clone().into(), RowAction::Mount(v.device.clone()));
            Row { place: Some(PlaceIcon::FixedDrive), ..row }
        }));
    }
    rows
}
