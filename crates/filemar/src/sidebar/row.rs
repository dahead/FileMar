//! The pane's rows: what a row shows and does, the headers and the actions of the pane's rows and menus.

use filemar_core::cloud::{CloudId, CloudProvider, SyncPairId};
use filemar_core::folder_colors::Rgb;
use filemar_core::navigation::FavoriteTarget;
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::navigation::Visibility;
use filemar_core::step::Step;
use filemar_fs::path::{ItemPath, LocalPath, PathCase, Place, SearchView};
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
    /// Show or hide a section.
    ShowSection(Section, Visibility),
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
    pub(crate) indent: u8,
    /// Whether the place can be reached.
    pub(crate) state: RowState,
    pub(crate) kind: RowKind,
}

/// What a row stands for; a click shows its place, opens its file or runs its action ([`Row::open_action`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// A place of the section itself: a favorite folder, a user folder, a drive, a network location, a connected
    /// server's folder, This PC, the trash. `icon`: the kind of place (`None`: a plain folder, or a favorite whose
    /// place the window looks up).
    Place { place: Place, icon: Option<PlaceIcon> },
    /// A subfolder shown by expanding a row (the folder tree), not an entry of the section itself.
    Subfolder(LocalPath),
    /// The line that ends a folder with more subfolders than the tree shows (`hidden` of them are left out); a
    /// click shows the folder in the list.
    More { folder: LocalPath, hidden: usize },
    /// A favorite file: opened with its application; no drop target.
    File(ItemPath),
    /// A tag of the Tags section: the items carrying it.
    Tag { id: TagId, color: Rgb },
    /// A saved search of the Saved searches section: its results.
    SavedSearch(SavedSearchId),
    /// A sync client's folder, or the folder that holds an account's folders.
    Cloud { folder: LocalPath, account: Box<CloudAccount> },
    /// An rsync pair and its folder on this computer (`None`: not entered yet, a click edits the pair).
    Pair { folder: Option<LocalPath>, state: Box<PairState> },
    /// A volume that is not mounted (its device): a click mounts it.
    Mount(DevicePath),
    /// A remembered server that is not connected (its address): a click connects it.
    Connect(ServerAddress),
}

impl Row {
    /// A reachable row of the section itself.
    pub(crate) fn new(section: Section, name: SharedString, kind: RowKind) -> Row {
        Row { section, name, indent: 0, state: RowState::default(), kind }
    }

    /// The row grayed out.
    pub(crate) fn dimmed(mut self) -> Row {
        self.state.dim = true;
        self
    }

    /// The place the row shows; none for a favorite file and a row that stands for an action.
    pub(crate) fn place(&self) -> Option<Place> {
        match &self.kind {
            RowKind::Place { place, .. } => Some(place.clone()),
            RowKind::Tag { id, .. } => Some(Place::Tag(id.clone())),
            RowKind::SavedSearch(id) => Some(Place::SavedSearch(SearchView::of(*id))),
            RowKind::Subfolder(_) | RowKind::More { .. } | RowKind::Cloud { .. } | RowKind::Pair { .. } => {
                self.local_folder().cloned().map(Place::Folder)
            }
            RowKind::File(_) | RowKind::Mount(_) | RowKind::Connect(_) => None,
        }
    }

    /// The folder on this computer the row shows (a drive, a user folder, a cloud folder, a folder of the tree).
    pub(crate) fn local_folder(&self) -> Option<&LocalPath> {
        match &self.kind {
            RowKind::Place { place, .. } => place.local_folder(),
            RowKind::Subfolder(folder) | RowKind::More { folder, .. } | RowKind::Cloud { folder, .. } => Some(folder),
            RowKind::Pair { folder, .. } => folder.as_ref(),
            RowKind::File(_)
            | RowKind::Tag { .. }
            | RowKind::SavedSearch(_)
            | RowKind::Mount(_)
            | RowKind::Connect(_) => None,
        }
    }

    /// The tag of a row of the Tags section; the row shows the items carrying it.
    pub(crate) fn tag(&self) -> Option<&TagId> {
        match &self.kind {
            RowKind::Tag { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The saved search of a row of the Saved searches section; the row shows its results.
    pub(crate) fn saved_search(&self) -> Option<SavedSearchId> {
        match &self.kind {
            RowKind::SavedSearch(id) => Some(*id),
            _ => None,
        }
    }

    /// A favorite file.
    pub(crate) fn is_file(&self) -> bool {
        matches!(self.kind, RowKind::File(_))
    }

    /// The volume the row stands for, whose properties are its capacity and free space: an entry of the Drives
    /// section, a network location or the root of a file system on this computer.
    pub(crate) fn volume(&self) -> Option<&LocalPath> {
        let RowKind::Place { place, .. } = &self.kind else { return None };
        let folder = place.local_folder()?;
        let volume = self.section == Section::Drives || self.state.network.is_some() || folder.parent().is_none();
        volume.then_some(folder)
    }

    /// A row of the folder tree (a subfolder, or the line for the ones left out), not an entry of the section.
    pub(crate) fn is_sub(&self) -> bool {
        matches!(self.kind, RowKind::Subfolder(_) | RowKind::More { .. })
    }

    /// No folder of the file system: a virtual folder (This PC, the trash, a tag, a saved search) or an action.
    pub(crate) fn is_virtual(&self) -> bool {
        match &self.kind {
            RowKind::File(_) => false,
            _ => self.place().is_none_or(|place| place.is_virtual()),
        }
    }

    /// The items are files on this computer, to be read and changed in place.
    pub(crate) fn items_local(&self) -> bool {
        match &self.kind {
            RowKind::File(path) => path.is_local(),
            _ => self.place().is_some_and(|place| place.items_local()),
        }
    }

    /// The row's folder takes new items; a favorite file can be marked like one.
    pub(crate) fn takes_items(&self) -> bool {
        match &self.kind {
            RowKind::File(_) => true,
            _ => self.place().is_some_and(|place| place.takes_items()),
        }
    }

    /// The kind of place, which picks the icon (`None`: a plain folder, a file, a tag or a saved search).
    pub(crate) fn icon(&self) -> Option<PlaceIcon> {
        match &self.kind {
            RowKind::Place { icon, .. } => *icon,
            RowKind::Cloud { account, .. } => Some(PlaceIcon::Cloud(account.provider)),
            RowKind::Pair { .. } => Some(PlaceIcon::Cloud(CloudProvider::Rsync)),
            RowKind::Mount(_) => Some(PlaceIcon::FixedDrive),
            RowKind::Connect(_) => Some(PlaceIcon::NetworkDriveOff),
            RowKind::Subfolder(_)
            | RowKind::More { .. }
            | RowKind::File(_)
            | RowKind::Tag { .. }
            | RowKind::SavedSearch(_) => None,
        }
    }

    /// What the settings hide a cloud row by: its provider and its account or pair.
    pub(crate) fn cloud_id(&self) -> Option<(CloudProvider, CloudId)> {
        match &self.kind {
            RowKind::Cloud { account, .. } => Some((account.provider, account.id.clone())),
            RowKind::Pair { state, .. } => Some((CloudProvider::Rsync, CloudId::Rsync(state.id))),
            _ => None,
        }
    }

    /// The rsync pair of a pair's row.
    pub(crate) fn pair(&self) -> Option<&PairState> {
        match &self.kind {
            RowKind::Pair { state, .. } => Some(state),
            _ => None,
        }
    }

    /// The row's place or file written as a path, for the item commands that take paths (their targets,
    /// Properties, Copy path, Paste); none for an action.
    pub(crate) fn command_path(&self) -> Option<PathBuf> {
        match &self.kind {
            RowKind::File(path) => Some(path.to_path_buf()),
            _ => self.place().map(|place| place.to_path()),
        }
    }

    /// The favorite the row stands for: its place or file; none for an action.
    pub(crate) fn favorite(&self) -> Option<FavoriteTarget> {
        match &self.kind {
            RowKind::File(path) => Some(FavoriteTarget::File(path.clone())),
            _ => self.place().map(FavoriteTarget::Folder),
        }
    }

    /// What a click (or Open) on the row does: its action, open its file, or show its folder.
    pub(crate) fn open_action(&self) -> SideAction {
        match &self.kind {
            RowKind::Mount(device) => SideAction::Mount(device.clone()),
            RowKind::Connect(address) => SideAction::ConnectRemembered(address.clone()),
            RowKind::Pair { folder: None, state } => SideAction::EditPair(state.id),
            RowKind::File(path) => SideAction::OpenFile(path.clone()),
            RowKind::Place { place, .. } => SideAction::Go(place.clone()),
            RowKind::Tag { id, .. } => SideAction::Go(Place::Tag(id.clone())),
            RowKind::SavedSearch(id) => SideAction::Go(Place::SavedSearch(SearchView::of(*id))),
            RowKind::Subfolder(folder)
            | RowKind::More { folder, .. }
            | RowKind::Cloud { folder, .. }
            | RowKind::Pair { folder: Some(folder), .. } => SideAction::Go(Place::Folder(folder.clone())),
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

/// A sync client's folder: what the settings hide it by and what its tooltip names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CloudAccount {
    pub(crate) provider: CloudProvider,
    pub(crate) id: CloudId,
    /// The account (`alice@cloud.example.com`), where the client names one.
    pub(crate) account: Option<String>,
}

/// An rsync pair as its row shows it: whether it runs, and its last run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PairState {
    pub(crate) id: SyncPairId,
    pub(crate) busy: bool,
    pub(crate) last: Option<filemar_core::cloud::SyncRun>,
    /// Both sides in the order the copies go.
    pub(crate) route: filemar_core::cloud::SyncRoute,
}
