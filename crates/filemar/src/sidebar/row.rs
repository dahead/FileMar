//! The pane's rows: what a row shows and does, the headers and the actions of the pane's rows and menus.

use filemar_core::cloud::{CloudId, CloudProvider, SyncPairId};
use filemar_core::navigation::FavoriteTarget;
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::step::Step;
use filemar_fs::path::{ItemPath, LocalPath, PathCase, Place};
use filemar_fs::search::SavedSearchId;
use filemar_fs::server::{ServerAddress, UserName};
use filemar_fs::tags::TagId;
use filemar_platform::{DevicePath, Location, NetworkSource, PlaceIcon};
use gpui::SharedString;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(crate) enum SideAction {
    Go(Place),
    GoNewTab(Place),
    /// A favorite file: open it, show it in its folder.
    OpenFile(ItemPath),
    ShowInFolder(ItemPath),
    /// Move a section up or down among the shown ones.
    MoveSection(Section, Step),
    /// Show (false) or hide (true) a section.
    HideSection(Section, bool),
    /// Open the settings page that manages the section's list (Favorites).
    Manage(Section),
    /// Connect a remembered network drive (path, share).
    Reconnect(LocalPath, NetworkSource),
    /// Disconnect a network drive, unmount a network mount (a folder on this computer) or end a server's
    /// connection (a server's folder).
    Disconnect(Place),
    /// Leave a cloud account or entry out of the navigation pane.
    HideCloud(filemar_core::cloud::CloudId),
    /// Read the sync clients' folders again.
    RefreshCloud,
    /// Mount the volume of a row that is not mounted (its device), then show it.
    Mount(DevicePath),
    /// Connect a remembered server's row (its address): at once with a known login, else through "Connect to
    /// server".
    ConnectRemembered(ServerAddress),
    /// Open "Connect to server" for a remembered server (address, user).
    ConnectServer(ServerAddress, Option<UserName>),
    /// Forget a remembered server (its address).
    ForgetServer(ServerAddress),
    /// rsync pairs (by id): run, edit, remove (asks first); a new one.
    SyncPair(SyncPairId),
    EditPair(SyncPairId),
    RemovePair(SyncPairId),
    NewPair,
}

/// Whether a row's place can be reached.
#[derive(Clone, Debug, Default)]
pub(crate) struct RowState {
    /// Grayed out (disconnected network drive, unreachable location).
    pub(crate) dim: bool,
    /// A network location that did not answer (red mark).
    pub(crate) unreachable: bool,
    /// Network locations: whether connected, and where they come from.
    pub(crate) network: Option<RowNetwork>,
}

/// A network location's row: its connection and the share or export behind it, where the system names one.
#[derive(Clone, Debug)]
pub(crate) struct RowNetwork {
    pub(crate) link: NetLink,
    pub(crate) source: Option<Box<NetworkSource>>,
}

/// Whether a network location is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetLink {
    Connected,
    /// A drive the system remembers without a connection.
    Disconnected,
}

impl NetLink {
    pub(crate) fn of(connected: bool) -> NetLink {
        if connected { NetLink::Connected } else { NetLink::Disconnected }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) section: Section,
    pub(crate) name: SharedString,
    /// What a click on the row leads to.
    pub(crate) target: RowTarget,
    pub(crate) indent: u8,
    /// Whether the place can be reached.
    pub(crate) state: RowState,
    /// A subfolder shown by expanding a row (the folder tree), not an entry of the section itself.
    pub(crate) sub: bool,
    /// A tag of the Tags section (its place is the tag's): its color.
    pub(crate) tag_color: Option<filemar_core::folder_colors::Rgb>,
    /// The kind of place, which picks the icon (`None`: a plain folder or a file).
    pub(crate) icon: Option<PlaceIcon>,
    /// A cloud folder or rsync pair: provider, account.
    pub(crate) cloud: Option<Box<CloudTag>>,
}

/// What a row leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowTarget {
    /// A place shown on a click: a folder, a drive, a server's folder, This PC, the trash, a tag's items, a saved
    /// search's results.
    Place(Place),
    /// A favorite file: opened with its application; no drop target.
    File(ItemPath),
    /// An action instead of a place (a volume to mount, a server to connect).
    Action(RowAction),
}

/// A row that stands for an action instead of a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowAction {
    /// A volume that is not mounted (its device): mount it.
    Mount(DevicePath),
    /// A remembered server that is not connected (its address): connect it.
    Connect(ServerAddress),
    /// An rsync pair whose folder on this computer is not entered yet: edit it.
    EditPair(SyncPairId),
}

impl Row {
    /// The place the row shows; none for a favorite file and an action.
    pub(crate) fn place(&self) -> Option<&Place> {
        match &self.target {
            RowTarget::Place(place) => Some(place),
            RowTarget::File(_) | RowTarget::Action(_) => None,
        }
    }

    /// The tag of a row of the Tags section; the row shows the items carrying it.
    pub(crate) fn tag(&self) -> Option<&TagId> {
        match (&self.target, self.tag_color) {
            (RowTarget::Place(Place::Tag(tag)), Some(_)) => Some(tag),
            _ => None,
        }
    }

    /// The saved search of a row of the Saved searches section; the row shows its results.
    pub(crate) fn saved_search(&self) -> Option<SavedSearchId> {
        match &self.target {
            RowTarget::Place(Place::SavedSearch(id)) if self.section == Section::SavedSearches => Some(*id),
            _ => None,
        }
    }

    /// The folder on this computer the row shows (a drive, a user folder, a folder of the tree).
    pub(crate) fn local_folder(&self) -> Option<&LocalPath> {
        self.place().and_then(Place::local_folder)
    }

    /// A favorite file.
    pub(crate) fn is_file(&self) -> bool {
        matches!(self.target, RowTarget::File(_))
    }

    /// No folder of the file system: a virtual folder (This PC, the trash, a tag, a saved search) or an action.
    pub(crate) fn is_virtual(&self) -> bool {
        match &self.target {
            RowTarget::Place(place) => place.is_virtual(),
            RowTarget::File(_) => false,
            RowTarget::Action(_) => true,
        }
    }

    /// The row's place or file written as a path, for the item commands that take paths (their targets,
    /// Properties, Copy path, Paste); none for an action.
    pub(crate) fn command_path(&self) -> Option<PathBuf> {
        match &self.target {
            RowTarget::Place(place) => Some(place.to_path()),
            RowTarget::File(path) => Some(path.to_path_buf()),
            RowTarget::Action(_) => None,
        }
    }

    /// The favorite the row stands for: its place or file; none for an action.
    pub(crate) fn favorite(&self) -> Option<FavoriteTarget> {
        match &self.target {
            RowTarget::Place(place) => Some(FavoriteTarget::Folder(place.clone())),
            RowTarget::File(path) => Some(FavoriteTarget::File(path.clone())),
            RowTarget::Action(_) => None,
        }
    }

    /// What a click (or Open) on the row does: its action, open its file, or show its folder.
    pub(crate) fn open_action(&self) -> SideAction {
        match &self.target {
            RowTarget::Action(RowAction::Mount(device)) => SideAction::Mount(device.clone()),
            RowTarget::Action(RowAction::Connect(address)) => SideAction::ConnectRemembered(address.clone()),
            RowTarget::Action(RowAction::EditPair(id)) => SideAction::EditPair(*id),
            RowTarget::File(path) => SideAction::OpenFile(path.clone()),
            RowTarget::Place(place) => SideAction::Go(place.clone()),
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

/// What the pane's rows are built from besides the settings.
#[derive(Clone, Copy)]
pub(crate) struct Sources<'a> {
    /// The locations read at start (`None` while they are read).
    pub(crate) locations: Option<&'a [Location]>,
    pub(crate) net: &'a std::sync::Arc<crate::network::NetSnapshot>,
    pub(crate) case: PathCase,
    /// The rsync pairs' last runs (session).
    pub(crate) runs: &'a std::collections::BTreeMap<SyncPairId, filemar_core::cloud::SyncRun>,
    /// The rsync pairs running now, and the version of their state (`sync::version`).
    pub(crate) running: &'a [SyncPairId],
    pub(crate) sync_version: u64,
}

/// A grayed row that stands for `action` instead of a place.
pub(crate) fn action_row(section: Section, name: SharedString, action: RowAction) -> Row {
    let state = RowState { dim: true, ..RowState::default() };
    Row { state, ..plain_row(section, name, RowTarget::Action(action)) }
}

pub(crate) fn plain_row(section: Section, name: SharedString, target: RowTarget) -> Row {
    Row {
        section,
        name,
        target,
        indent: 0,
        state: RowState::default(),
        sub: false,
        tag_color: None,
        icon: None,
        cloud: None,
    }
}

/// What a cloud row stands for (hiding, its tooltip, the rsync pair's actions).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CloudTag {
    pub(crate) provider: CloudProvider,
    pub(crate) id: CloudId,
    /// The account (`alice@cloud.example.com`) or, for an rsync pair, the remote side.
    pub(crate) account: Option<String>,
    /// An rsync pair: whether it runs, and its last run.
    pub(crate) pair: Option<PairState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PairState {
    pub(crate) id: SyncPairId,
    pub(crate) busy: bool,
    pub(crate) last: Option<filemar_core::cloud::SyncRun>,
    /// Both sides in the order the copies go.
    pub(crate) route: filemar_core::cloud::SyncRoute,
}
