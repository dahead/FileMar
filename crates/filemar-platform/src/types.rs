//! Data types exchanged between the platform layer and the app.

pub use filemar_core::cloud::{CloudId, CloudProvider};
pub use filemar_core::program::RunAs;
use filemar_fs::listing::{Owner, UnixMode};
use filemar_fs::path::{DriveLetter, LocalPath};
pub use filemar_fs::server::NetworkSource;
use filemar_fs::time::Timestamp;
use filemar_i18n::t;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

/// An RGBA image with straight (not premultiplied) alpha, rows top to bottom.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Image({}x{})", self.width, self.height)
    }
}

impl Image {}

/// Native handle of the window that owns a dialog (Windows `HWND`, never null); where no window owns it, the ports
/// take `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParentWindow(pub(crate) std::num::NonZeroIsize);

impl ParentWindow {
    /// The handle of `window` where dialogs take an owner (a Windows `HWND`); `None` on other window systems.
    pub fn of(window: &crate::NativeWindow) -> Option<ParentWindow> {
        match window.window {
            raw_window_handle::RawWindowHandle::Win32(handle) => Some(ParentWindow(handle.hwnd)),
            _ => None,
        }
    }
}

/// The file [`crate::Launcher::apps_for`] finds applications for.
#[derive(Clone, Copy, Debug)]
pub enum AppsFor<'a> {
    /// A file on this computer: its type may be sniffed from its content.
    Local(&'a LocalPath),
    /// A file on a server, known by its name only.
    Named(&'a OsStr),
}

/// A program to start ([`crate::Launcher::launch`], [`crate::Launcher::capture`]).
#[derive(Clone, Debug)]
pub struct LaunchRequest {
    /// A path or a program on the `PATH`; for [`RunAs::Normal`] and [`RunAs::Admin`] also a document or URL to open.
    pub program: OsString,
    pub args: Vec<OsString>,
    /// The working folder; `None`: filemar's own.
    pub dir: Option<LocalPath>,
    pub run_as: RunAs,
}

/// What ends filemar's process ([`crate::System::settle_restart`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessEnd {
    /// filemar quits by itself: the user quit it or closed its last window, or a new process takes its place.
    Quit,
    /// Something else ends it: the desktop went away, or the system asked it to quit.
    FromOutside,
}

/// What became of a started program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    Running,
    /// The user declined the system's prompt (elevation, account); nothing started.
    Declined,
}

/// What the user knows the trash as, which also words the commands on it ("Empty Recycle Bin").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrashName {
    /// "Trash" (Linux desktops, macOS).
    #[default]
    Trash,
    /// "Recycle Bin" (Windows).
    RecycleBin,
}

impl TrashName {
    /// The name, a message id.
    pub fn label(self) -> &'static str {
        match self {
            TrashName::Trash => filemar_i18n::tr_mark!("common.trash"),
            TrashName::RecycleBin => filemar_i18n::tr_mark!("common.recycle_bin"),
        }
    }
}

/// What "Create shortcut" makes of an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkKind {
    /// A symbolic link "Link to name".
    #[default]
    Symlink,
    /// A shell link "name - Shortcut.lnk" (Windows).
    ShellLink,
}

impl LinkKind {
    /// The first free path in `dir` for a shortcut to `target`: named after the target in the UI language, counted
    /// up when that name is taken. A shell link is a file whatever the target is.
    pub fn free_path(self, dir: &std::path::Path, target: &filemar_fs::path::Item) -> PathBuf {
        use filemar_fs::path::{NameShape, unique_name};
        let name = target.name();
        match self {
            LinkKind::ShellLink => {
                unique_name(dir, filemar_i18n::tf!("common.shortcut_lnk", name), NameShape::File, None)
            }
            LinkKind::Symlink => unique_name(dir, filemar_i18n::tf!("common.link_to", name), target.name_shape(), None),
        }
    }
}

/// The system filemar runs on, for what differs by it without being a function of its own: the examples shown for
/// paths, the keyboard, the usual update package, where to get a missing program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Os {
    #[default]
    Linux,
    Windows,
    MacOs,
}

impl Os {
    /// The address of a share as it is typed here, the example in an empty address field.
    pub fn share_example(self) -> &'static str {
        match self {
            Os::Linux | Os::MacOs => "smb://server/share",
            Os::Windows => r"\\server\share",
        }
    }

    /// A folder of the user's as it is typed here, the example in an empty folder field.
    pub fn folder_example(self) -> &'static str {
        match self {
            Os::Linux => "/home/me/site",
            Os::Windows => r"C:\Users\me\site",
            Os::MacOs => "/Users/me/site",
        }
    }

    /// The conventions its keyboards follow.
    pub fn keyboard(self) -> filemar_core::keys::Keyboard {
        match self {
            Os::Linux | Os::Windows => filemar_core::keys::Keyboard::Pc,
            Os::MacOs => filemar_core::keys::Keyboard::Mac,
        }
    }

    /// Where to get rsync when it is missing, a message id.
    pub fn rsync_source(self) -> &'static str {
        match self {
            Os::Linux => filemar_i18n::tr_mark!("prefs.rsync_get_linux"),
            Os::Windows => filemar_i18n::tr_mark!("prefs.rsync_get_windows"),
            Os::MacOs => filemar_i18n::tr_mark!("prefs.rsync_get_macos"),
        }
    }

    /// The setting that makes filemar the system's file manager, a message id: macOS leaves folders to the Finder.
    pub fn default_file_manager_label(self) -> &'static str {
        match self {
            Os::Linux | Os::Windows => filemar_i18n::tr_mark!("prefs.open_folders_filemar"),
            Os::MacOs => filemar_i18n::tr_mark!("prefs.show_items_drives_filemar"),
        }
    }

    /// What that setting changes, a message id.
    pub fn default_file_manager_help(self) -> &'static str {
        match self {
            Os::Linux | Os::Windows => filemar_i18n::tr_mark!("prefs.folders_drives_open_filemar"),
            Os::MacOs => filemar_i18n::tr_mark!("prefs.drives_open_filemar_macos"),
        }
    }

    /// The package a copy that cannot replace itself (a package manager updates it) is told about.
    pub fn usual_package(self) -> filemar_core::update::PackageKind {
        match self {
            Os::Linux => filemar_core::update::PackageKind::Tarball,
            Os::Windows => filemar_core::update::PackageKind::Zip,
            Os::MacOs => filemar_core::update::PackageKind::AppBundle,
        }
    }
}

/// Who draws a window's minimize, maximize and close buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaptionButtons {
    /// The app, at the right end of its title bar.
    #[default]
    App,
    /// The system, over the left end of the app's title bar (macOS), which leaves room for them.
    SystemLeft,
}

/// Where the app's menu bar is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuBarPlace {
    /// In the window, drawn by the app.
    #[default]
    Window,
    /// At the top of the screen, drawn by the system (macOS).
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub os: Os,
    /// The system has its own "Open with" dialog (Windows); otherwise the app lists [`AppInfo`]s.
    pub open_with_dialog: bool,
    /// What the user knows the trash as.
    pub trash_name: TrashName,
    /// What "Create shortcut" makes.
    pub shortcut: LinkKind,
    /// The system draws a thin border around the window whose color can be set (Windows 11,
    /// [`crate::WindowChrome::set_window_border_color`]); otherwise the app paints its own.
    pub system_border: bool,
    /// The system itself acts on the window areas the UI marks: a click on the maximize button and a double click
    /// on the title bar maximize or restore the window (Windows). The app must not do it a second time there;
    /// elsewhere the app asks the compositor.
    pub system_caption: bool,
    /// Who draws the window's buttons.
    pub caption_buttons: CaptionButtons,
    pub menu_bar: MenuBarPlace,
    /// `//server` is a server's share list like `\\server` (Windows); elsewhere `//usr` is the folder `/usr`.
    pub slash_share_lists: bool,
}

/// A volume that is present but not mounted (Linux, UDisks2): mounting it gives it a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// What [`crate::Volumes::mount`] takes.
    pub device: DevicePath,
    /// The file system label, else a size like "16 GB volume".
    pub name: String,
}

/// A desktop file ID, e.g. `org.gnome.TextEditor.desktop` (a file in a subfolder of `applications` has the subfolder
/// in it, `-` for `/`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DesktopId(String);

impl DesktopId {
    /// The ID written `text`; `None` for nothing written.
    pub fn new(text: &str) -> Option<DesktopId> {
        let text = text.trim();
        (!text.is_empty()).then(|| DesktopId(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for DesktopId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// An application that can open a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    pub name: String,
    /// The default application for this file type.
    pub is_default: bool,
    pub start: AppStart,
}

/// How the system starts an application with a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppStart {
    /// By the command line of its desktop entry (Linux).
    Entry(DesktopApp),
    /// By its application folder, `/Applications/Preview.app` (macOS).
    Bundle(PathBuf),
}

/// What a desktop entry says about starting its application (Linux).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopApp {
    pub id: DesktopId,
    /// The `Exec` value with its field codes.
    pub exec: crate::common::ExecLine<crate::common::FieldCode>,
    pub icon: Option<String>,
    /// Runs in a terminal (desktop entry `Terminal=true`: vim, htop); started inside the desktop's terminal.
    pub terminal: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardFiles {
    pub paths: Vec<PathBuf>,
    pub intent: ClipboardIntent,
}

/// What files put on the clipboard are for: a copy, or a move (cut) when they are pasted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardIntent {
    Copy,
    Cut,
}

/// What "Connect to server" connects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectRequest {
    pub address: filemar_fs::server::ServerAddress,
    pub credentials: Credentials,
    /// Windows: the drive letter the share gets (`None`: none, the UNC path is shown).
    pub drive: Option<DriveMapping>,
}

/// Who logs in to a share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Credentials {
    /// Nothing given: anonymously (Linux) or with the signed-in user's credentials (Windows).
    Default,
    /// A user (given apart from the address, or the address's own) and its password, if one was given.
    User { name: filemar_fs::server::UserName, password: Option<filemar_fs::server::Secret> },
    /// Only a password: for the signed-in user (Windows) or the user the server asks for.
    Password(filemar_fs::server::Secret),
}

impl Credentials {
    /// The credentials of a user (`None`: none given) and a password (`None`: none given).
    pub fn of(user: Option<filemar_fs::server::UserName>, password: Option<filemar_fs::server::Secret>) -> Credentials {
        match (user, password) {
            (Some(name), password) => Credentials::User { name, password },
            (None, Some(password)) => Credentials::Password(password),
            (None, None) => Credentials::Default,
        }
    }

    /// The user given, if any.
    pub fn user(&self) -> Option<&filemar_fs::server::UserName> {
        match self {
            Credentials::User { name, .. } => Some(name),
            Credentials::Default | Credentials::Password(_) => None,
        }
    }

    /// The password given, if any.
    pub fn password(&self) -> Option<&filemar_fs::server::Secret> {
        match self {
            Credentials::User { password, .. } => password.as_ref(),
            Credentials::Password(password) => Some(password),
            Credentials::Default => None,
        }
    }
}

/// A share connected to a drive letter (Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriveMapping {
    pub letter: DriveLetter,
    /// A persistent connection, restored at sign-in.
    pub persistent: bool,
}

/// Sidebar group a location belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocationGroup {
    /// Home, Desktop, Documents, Downloads, ...
    User,
    /// OneDrive and synced SharePoint/Teams libraries.
    Cloud,
    /// GTK bookmarks.
    Bookmarks,
    /// Local drives and mounted volumes.
    Drives,
    /// Network drives and network mounts.
    Network,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocationKind {
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Folder,
    /// A folder a sync client keeps.
    Cloud(CloudProvider),
    FixedDrive,
    RemovableDrive,
    OpticalDrive,
    /// A network drive or mount; `connected = false` for a remembered mapping that is not connected.
    NetworkDrive {
        connected: bool,
    },
}

impl LocationKind {
    /// A drive or mount of its own, no folder on one.
    pub fn is_drive(self) -> bool {
        match self {
            LocationKind::FixedDrive
            | LocationKind::RemovableDrive
            | LocationKind::OpticalDrive
            | LocationKind::NetworkDrive { .. } => true,
            LocationKind::Home
            | LocationKind::Desktop
            | LocationKind::Documents
            | LocationKind::Downloads
            | LocationKind::Pictures
            | LocationKind::Music
            | LocationKind::Videos
            | LocationKind::Folder
            | LocationKind::Cloud(_) => false,
        }
    }

    /// A drive whose medium can be taken out: it offers "Eject".
    pub fn ejectable(self) -> bool {
        matches!(self, LocationKind::RemovableDrive | LocationKind::OpticalDrive)
    }
}

/// The kind of a place, which picks its icon (navigation pane, This PC, tabs, address bar): Explorer's and the
/// freedesktop icon theme's icons for drives, user folders and the like instead of the plain folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceIcon {
    ThisPc,
    Trash,
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Cloud(CloudProvider),
    /// An rsync pair's folder on this computer.
    SyncPair,
    FixedDrive,
    RemovableDrive,
    OpticalDrive,
    NetworkDrive,
    /// A remembered network drive that is not connected.
    NetworkDriveOff,
}

impl PlaceIcon {
    /// The icon of a location; `None` for a plain folder (bookmarks), which keeps the folder icon.
    pub fn of(kind: LocationKind) -> Option<Self> {
        Some(match kind {
            LocationKind::Home => Self::Home,
            LocationKind::Desktop => Self::Desktop,
            LocationKind::Documents => Self::Documents,
            LocationKind::Downloads => Self::Downloads,
            LocationKind::Pictures => Self::Pictures,
            LocationKind::Music => Self::Music,
            LocationKind::Videos => Self::Videos,
            LocationKind::Folder => return None,
            LocationKind::Cloud(p) => Self::Cloud(p),
            LocationKind::FixedDrive => Self::FixedDrive,
            LocationKind::RemovableDrive => Self::RemovableDrive,
            LocationKind::OpticalDrive => Self::OpticalDrive,
            LocationKind::NetworkDrive { connected: true } => Self::NetworkDrive,
            LocationKind::NetworkDrive { connected: false } => Self::NetworkDriveOff,
        })
    }

    /// Folder-shaped places, which a folder color the user chose paints over (user folders, cloud roots, rsync pairs); drives,
    /// This PC and the trash always show their own icon.
    pub fn is_folder(self) -> bool {
        matches!(
            self,
            Self::Home
                | Self::Desktop
                | Self::Documents
                | Self::Downloads
                | Self::Pictures
                | Self::Music
                | Self::Videos
                | Self::Cloud(_)
                | Self::SyncPair
        )
    }

    /// The icon may depend on the path, not only on the kind (Windows: a local drive's or a user / OneDrive
    /// folder's own icon). Network, removable and optical drives are never asked: they may sleep or be empty.
    pub fn per_path(self) -> bool {
        self == Self::FixedDrive || self.is_folder() && !self.own_glyph()
    }

    /// The system has no icon of this place: filemar always draws its own (an rsync pair's folder).
    pub(crate) fn own_glyph(self) -> bool {
        self == Self::SyncPair
    }
}

/// A drive or mounted volume as This PC lists it: its root folder and its display name ("System (C:)", "Data
/// (/dev/sda1)").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThisPcDrive {
    pub root: LocalPath,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub name: crate::LocationName,
    pub path: LocalPath,
    pub group: LocationGroup,
    pub kind: LocationKind,
    /// Nesting level (SharePoint libraries below their organization folder).
    pub indent: u8,
    /// A network drive's or mount's source, mounted cloud storage included.
    pub network: Option<NetworkSource>,
    /// The block device of a local volume where the system names one, shown in This PC.
    pub device: Option<DevicePath>,
    /// A cloud folder's account (hiding, actions, tooltip).
    pub cloud: Option<CloudEntry>,
    /// A listing knows which files in the folder are only online (from the system or the sync client): the Status column is shown in it.
    pub sync_state: bool,
}

impl Location {
    pub fn new(
        name: impl Into<crate::LocationName>,
        path: LocalPath,
        group: LocationGroup,
        kind: LocationKind,
    ) -> Self {
        Self {
            name: name.into(),
            path,
            group,
            kind,
            indent: 0,
            network: None,
            device: None,
            cloud: None,
            sync_state: false,
        }
    }

    /// Reached over the network through a mount or drive of its own: it can be disconnected and may not answer.
    pub fn is_network_mount(&self) -> bool {
        self.group == LocationGroup::Network || self.network.is_some()
    }

    /// The folder at `path` that a sync client keeps for `entry`.
    pub fn cloud(name: impl Into<crate::LocationName>, path: LocalPath, entry: CloudEntry) -> Self {
        let kind = LocationKind::Cloud(entry.id.provider());
        Self { cloud: Some(entry), ..Self::new(name, path, LocationGroup::Cloud, kind) }
    }
}

/// The block device of a volume, as the system names it (`/dev/sda1`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DevicePath(PathBuf);

impl DevicePath {
    /// A device the system names (UDisks2's `Device`).
    pub fn from_system(path: impl Into<PathBuf>) -> DevicePath {
        DevicePath(path.into())
    }

    /// The device a mount source names (`/dev/sda1`); `None` for another source (`tmpfs`, `server:/export`).
    pub fn of_mount_source(source: &str) -> Option<DevicePath> {
        source.starts_with("/dev/").then(|| DevicePath(PathBuf::from(source)))
    }

    pub fn as_path(&self) -> &std::path::Path {
        &self.0
    }
}

impl std::fmt::Display for DevicePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.display().fmt(f)
    }
}

/// The sync client's entry of a cloud folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudEntry {
    pub id: CloudId,
    /// The account as the user knows it (`alice@cloud.example.com`), where the client names one.
    pub account: Option<String>,
}

/// Whether the system may ask the user (for a password) while it connects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    MayAsk,
    Silent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskSpace {
    pub total: u64,
    /// Bytes available to the current user.
    pub free: u64,
}

impl std::ops::Add for DiskSpace {
    type Output = DiskSpace;

    fn add(self, other: DiskSpace) -> DiskSpace {
        DiskSpace { total: self.total + other.total, free: self.free + other.free }
    }
}

/// The space of several drives together (none: nothing).
impl std::iter::Sum for DiskSpace {
    fn sum<I: Iterator<Item = DiskSpace>>(drives: I) -> DiskSpace {
        drives.fold(DiskSpace { total: 0, free: 0 }, |a, b| a + b)
    }
}

/// What the tray icon shows.
#[derive(Clone, Debug)]
pub struct TraySpec {
    pub tooltip: String,
    pub icon: Image,
    pub menu: Vec<TrayItem>,
}

/// An entry of the tray icon's context menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayItem {
    /// A command: [`TrayEvent::Menu`] names `id` when it is chosen.
    Entry {
        id: TrayEntryId,
        label: String,
    },
    Separator,
}

/// The app's name for an entry of the tray menu, given back when the entry is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrayEntryId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// The icon was clicked (left click / primary activation).
    Activate,
    /// A menu entry was chosen.
    Menu(TrayEntryId),
}

pub(crate) type TrayCallback = Arc<dyn Fn(TrayEvent) + Send + Sync>;

/// Keeps the tray icon alive; dropping it removes the icon.
pub trait TrayHandle: Send {
    fn set_tooltip(&self, tooltip: &str);
}

/// The user's accent color in the shades the system uses on light and on dark backgrounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccentColors {
    pub light: filemar_core::folder_colors::Rgb,
    pub dark: filemar_core::folder_colors::Rgb,
}

/// A right the user gives a program in the system's settings, and without which the system keeps items from it whatever
/// their own permissions are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessGrant {
    /// Reading every folder, also the trash and other programs' data (macOS).
    FullDiskAccess,
}

impl AccessGrant {
    /// Where the user gives it, a message id.
    pub fn hint(self) -> &'static str {
        match self {
            AccessGrant::FullDiskAccess => filemar_i18n::tr_mark!("platform.allow_full_disk_access"),
        }
    }
}

/// The system's name of a language and region, as it gives it ("de-DE", "en_US.UTF-8").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale(String);

impl Locale {
    /// The locale named `text`; `None` for nothing named.
    pub fn new(text: impl Into<String>) -> Option<Locale> {
        let text = text.into();
        (!text.trim().is_empty()).then_some(Locale(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A point on the screen in physical pixels (the system's own coordinates).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicalPoint {
    pub x: i32,
    pub y: i32,
}

/// Who did what a window call asked: the platform, or nobody yet, so the UI toolkit's own call must do it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    Done,
    LeftToToolkit,
}

/// The trash's own id of one of its items (restore and delete it by this; Windows: its path inside
/// `$Recycle.Bin`, Linux: its `.trashinfo` file).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TrashId(std::ffi::OsString);

impl TrashId {
    pub(crate) fn new(id: std::ffi::OsString) -> Self {
        TrashId(id)
    }

    pub fn as_os_str(&self) -> &std::ffi::OsStr {
        &self.0
    }
}

/// Which trash items to delete for good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PurgeScope {
    /// Everything: the trash is emptied.
    All,
    Items(Vec<TrashId>),
}

/// One item of the recycle bin / trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashEntry {
    pub id: TrashId,
    /// Its name before it was deleted.
    pub name: std::ffi::OsString,
    /// Where it was (full path); `None` where the trash does not say (macOS: deleted by another program).
    pub original: Option<PathBuf>,
    /// Its content inside the trash (open, preview, copy out).
    pub real: filemar_fs::path::LocalPath,
    /// When it was deleted.
    pub deleted: Option<Timestamp>,
    /// Bytes of a file (0 for folders).
    pub size: u64,
    pub is_dir: bool,
}

/// What became of one trash item handed to [`crate::TrashBin::trash_restore_each`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrashRestored {
    /// Back at this path.
    Done(PathBuf),
    /// Not restored: its original path and why (the place is taken, the move failed).
    Failed(filemar_fs::transfer::OpError),
    /// No item with this id is in the trash (any more).
    NotFound,
}

/// What [`crate::TrashBin::trash_purge_each`] tells while it deletes trash items for good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrashPurged {
    /// This many items are to be deleted (told once, before the first item).
    Count(usize),
    /// Deleting the item that was at this path (its original path) begins.
    Started(PathBuf),
    /// Deleted the item that was at this path.
    Done(PathBuf),
    /// Not deleted: the item's original path and why.
    Failed(filemar_fs::transfer::OpError),
}

/// Extra facts about one file or folder for the properties dialog (read on a worker).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDetails {
    /// Owning user (Windows: the account, `DOMAIN\name`).
    pub owner: Option<Owner>,
    /// Owning group (Unix).
    pub group: Option<Owner>,
    /// Unix permission bits where the file system has them; they can be changed with
    /// [`crate::Items::set_permissions`].
    pub mode: Option<UnixMode>,
    /// Access control entries (Windows), in the order of the list.
    pub access: Vec<AccessEntry>,
    /// Version resource of a program or library: each field with its value, e.g. the file version "1.2.3.4".
    pub version: Vec<(VersionField, String)>,
    /// Authenticode signature, for file types that can carry one (Windows).
    pub signature: Option<Signature>,
}

/// A field of a program's version resource (Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionField {
    FileDescription,
    Product,
    Company,
    Copyright,
    FileVersion,
    ProductVersion,
}

impl VersionField {
    /// The field's name, as the properties dialog shows it.
    pub fn label(self) -> &'static str {
        match self {
            VersionField::FileDescription => t("platform.file_description"),
            VersionField::Product => t("platform.product"),
            VersionField::Company => t("platform.company"),
            VersionField::Copyright => t("platform.copyright"),
            VersionField::FileVersion => t("platform.file_version"),
            VersionField::ProductVersion => t("platform.product_version"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessEntry {
    pub account: String,
    pub rights: AccessRights,
    pub ace: Ace,
    /// Inherited from the parent folder.
    pub inherited: bool,
}

/// The rights of an access entry, under the usual names of Explorer's security tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessRights {
    FullControl,
    Modify,
    ReadExecute,
    Read,
    Write,
    /// Any other combination.
    Special,
}

impl AccessRights {
    /// The rights' name, as the properties dialog shows it.
    pub fn label(self) -> &'static str {
        match self {
            AccessRights::FullControl => t("platform.full_control"),
            AccessRights::Modify => t("platform.modify"),
            AccessRights::ReadExecute => t("platform.read_execute"),
            AccessRights::Read => t("common.read"),
            AccessRights::Write => t("common.write"),
            AccessRights::Special => t("platform.special"),
        }
    }
}

/// Whether an access entry allows or denies its rights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ace {
    Allow,
    Deny,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signature {
    /// Valid, signed by this publisher.
    Valid(String),
    Unsigned,
    /// Signed, but the signature is not valid (reason).
    Invalid(String),
}

/// A stream to read from and write to (a local socket or pipe).
pub trait Duplex: io::Read + io::Write + Send {}

impl<T: io::Read + io::Write + Send> Duplex for T {}
