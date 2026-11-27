//! Platform layer. All operating-system-specific code lives in `windows/` and `linux/` behind the
//! [`Platform`] trait; the rest of the code base has no `#[cfg(target_os)]`.
//!
//! Everything that may block (icons, thumbnails, locations, clipboard, disk space) is meant to run on worker
//! threads, never on the UI thread.

/// Marks a UI text this crate hands to filemar, which translates it where it shows it (`t(text)`). The macro is the
/// text itself; it only tells filemar's text extractor (`filemar-i18n`) to take it into the catalogs.
macro_rules! tr_mark {
    ($text:literal) => {
        $text
    };
}

mod cloud_clients;
pub mod dnd;
pub mod failure;
pub mod image_util;
pub mod instance;
pub mod peers;
pub mod preview_host;
mod programs;
pub mod pty;
mod socket_serve;
pub mod temp;
pub mod thumbnail;
pub mod trash;
mod trash_folder;
mod types;
mod virtual_folders;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

/// Local sockets between filemar's processes: `Listener` and `Stream`, the same on both platforms.
#[cfg(target_os = "linux")]
pub use linux::local_socket;
#[cfg(windows)]
pub use windows::local_socket;

#[cfg(target_os = "linux")]
use linux::temp_folder;
#[cfg(windows)]
use windows::temp_folder;

pub use types::*;

use filemar_core::dir_reader::DirReader;
use filemar_core::file_ops::Trash;
use filemar_core::file_ops::attrs::Attributes;
use filemar_core::machine::FontFace;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Native handles of a window, as `raw-window-handle` provides them.
#[derive(Clone, Copy, Debug)]
pub struct NativeWindow {
    pub window: raw_window_handle::RawWindowHandle,
    pub display: raw_window_handle::RawDisplayHandle,
}

/// What a pointer drag on filemar's own window frame does: move the window or resize it at an edge or corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowDrag {
    Move,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Called (on any thread) when the app should draw the window again.
pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// A stream to read from and write to (a local socket or pipe).
pub trait Duplex: io::Read + io::Write + Send {}

impl<T: io::Read + io::Write + Send> Duplex for T {}

/// Operating-system services used by the app.
pub trait Platform: Send + Sync {
    /// Short name of the platform, e.g. for logs and the about dialog.
    fn name(&self) -> &'static str;
    /// Which optional functions this platform offers (the UI hides the others).
    fn capabilities(&self) -> Capabilities;
    fn path_case(&self) -> PathCase;
    fn name_rules(&self) -> NameRules;
    /// Fast native folder enumeration with full attributes.
    fn dir_reader(&self) -> Arc<dyn DirReader>;
    fn trash(&self) -> Arc<dyn Trash>;
    /// How much the system trash takes from the volume of the local path `path`: `None` where nothing goes to the
    /// trash there (a network or removable drive, a volume without a trash, or one set to delete at once), else the
    /// most bytes it holds (`u64::MAX`: no limit known). Blocking: call it from a worker.
    fn trash_room(&self, path: &Path) -> Option<u64>;
    /// What copying, moving and deleting need from the file system: file identity, a copy that keeps what the
    /// file system stores with a file, links as links (`filemar_core::file_ops::Files`).
    fn files(&self) -> Arc<dyn filemar_core::file_ops::Files>;
    /// Where the content of the trash item `id` lies (Windows: the id is that path; Linux: `files/` next to the
    /// `info/*.trashinfo` the id names).
    fn trash_content(&self, id: &std::ffi::OsStr) -> PathBuf;
    /// The items of the trash, newest first. Blocking: call it from a worker.
    fn trash_items(&self) -> io::Result<Vec<TrashEntry>> {
        trash_folder::list(&|id| self.trash_content(id))
    }
    /// Restores the trash items `ids` to where they were. Blocking.
    fn trash_restore(&self, ids: &[std::ffi::OsString]) -> Result<(), String> {
        trash_folder::restore(ids)
    }
    /// Restores the trash items `ids` one by one with one listing of the trash: `each(i, what)` hears what became
    /// of `ids[i]` and returns false to stop there. An item whose original place is taken stays in the trash.
    /// Blocking.
    fn trash_restore_each(&self, ids: &[std::ffi::OsString], each: &mut dyn FnMut(usize, TrashRestored) -> bool) {
        trash_folder::restore_each(ids, each);
    }
    /// Deletes the trash items `ids` for good one by one (`None`: every item, empties the trash) with one listing of
    /// the trash: `each` hears how many there are, then of each item as it starts and ends, and returns false to
    /// stop. Ids no longer in the trash are skipped. Fails only when the trash cannot be listed. Blocking.
    fn trash_purge_each(
        &self,
        ids: Option<&[std::ffi::OsString]>,
        each: &mut dyn FnMut(TrashPurged) -> bool,
    ) -> Result<(), String> {
        trash_folder::purge_each(ids, each)
    }
    /// Reads and changes the read-only / hidden flags and the times of items (set attributes and its undo).
    /// Blocking: call it from a worker.
    fn attributes(&self) -> Arc<dyn Attributes>;
    /// Reads and writes the tags stored in items (`filemar_core::tags`: Linux extended attribute, Windows alternate
    /// data stream). Blocking: call it from a worker.
    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore>;

    // ---- Icons and thumbnails (worker threads) --------------------------------------------------------------
    /// Icon of a file type (`ext` lowercase without dot, "" for none) or of a folder, about `size` px square.
    fn type_icon(&self, ext: &str, is_dir: bool, size: u32) -> Option<Image>;
    /// True if items of this type have their own icon (executables, shortcuts, folders with a custom icon).
    fn needs_item_icon(&self, ext: &str, attrs: u32) -> bool;
    /// Icon of one specific item, for types where [`Platform::needs_item_icon`] is true.
    fn item_icon(&self, path: &Path, size: u32) -> Option<Image>;
    /// Icon of a program given as a custom command's program: an absolute path or a name found on `PATH`
    /// (Windows: the executable's icon; Linux: the icon theme's icon of the program's name).
    fn program_icon(&self, program: &str, size: u32) -> Option<Image>;
    /// Icon of a place (drive, user folder, This PC, trash, …) at `path`, about `size` px square; `None` when the
    /// system has none (the caller draws its own glyph). Never touches a network or removable drive.
    fn place_icon(&self, place: PlaceIcon, path: &Path, size: u32) -> Option<Image>;
    /// Display name of a file type, e.g. "Text Document".
    fn type_name(&self, ext: &str, is_dir: bool) -> Option<String>;
    /// Thumbnail at most `size` px on the longer side; `None` if the file has no preview image.
    fn thumbnail(&self, path: &Path, size: u32) -> Option<Image>;

    // ---- Shell ----------------------------------------------------------------------------------------------
    /// Opens a file with its default application (or a folder in the system file manager).
    fn open(&self, path: &Path, parent: ParentWindow) -> io::Result<()>;
    /// Applications that can open `path`. Empty where the system offers its own chooser
    /// ([`Capabilities::open_with_dialog`]).
    fn apps_for(&self, path: &Path) -> Vec<AppInfo>;
    /// File managers, terminals and editors found on this computer that can open a folder (blocking: call from a
    /// worker).
    fn folder_programs(&self) -> Vec<FolderProgram>;
    /// Opens `path` with `app`, or shows the system's "Open with" dialog when `app` is `None`.
    fn open_with(&self, path: &Path, app: Option<&AppInfo>, parent: ParentWindow) -> io::Result<()>;
    /// Starts `path` with administrator rights ([`Capabilities::run_as_admin`]).
    fn run_as_admin(&self, path: &Path, parent: ParentWindow) -> io::Result<()>;
    /// Starts program `exe` with `args` and administrator rights; `Ok(false)` when the user declined
    /// ([`Capabilities::run_as_admin`]).
    fn run_elevated(&self, exe: &Path, args: &str) -> io::Result<bool>;
    /// Connects a remembered network drive again (`interactive`: the system may ask for credentials).
    fn reconnect_network(&self, path: &Path, remote: &str, interactive: bool) -> io::Result<()>;
    /// Disconnects a network drive or unmounts a network mount (blocking: workers only).
    fn disconnect_network(&self, path: &Path) -> io::Result<()>;
    /// Ejects the removable or optical drive at `path` ("Safely remove": Linux unmounts it and powers the
    /// drive off or ejects the medium). Blocking: workers only.
    fn eject(&self, _path: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// Unmounts the volume mounted at `path` ([`Capabilities::mount_volumes`]). Blocking: workers only.
    fn unmount(&self, _path: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// Volumes that are present but not mounted ([`Capabilities::mount_volumes`]). Blocking: workers only.
    fn mountable_volumes(&self) -> Vec<Volume> {
        Vec::new()
    }
    /// Mounts the volume `device` and returns where. Blocking: workers only.
    fn mount(&self, _device: &str) -> io::Result<PathBuf> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// Connects the server share of `request` and returns the folder it appears in. Blocking: workers only.
    fn connect_server(&self, request: &ConnectRequest) -> io::Result<PathBuf>;
    /// The protocols [`Platform::connect_server`] connects here (SMB and WebDAV everywhere).
    fn server_schemes(&self) -> &'static [filemar_core::cloud::server::Scheme];
    /// A connection to the user's SSH agent (Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's pipe);
    /// `NotFound` when none runs. The agent answers each request before the next one is sent. Blocking.
    fn ssh_agent(&self) -> io::Result<Box<dyn Duplex>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// Drive letters free for a new connection ([`Capabilities::drive_letters`]).
    fn free_drive_letters(&self) -> Vec<char> {
        Vec::new()
    }
    /// Calls `changed` (from a background thread) when volumes come or go: a stick plugged in, a volume mounted.
    fn watch_volumes(&self, _changed: Box<dyn Fn() + Send>) {}
    /// Asks the system to start filemar again with its windows after a system restart ("Restart apps after
    /// signing in", Windows; the new process gets [`RESTART_SWITCH`]). Nothing where the system has no such thing.
    fn register_restart(&self) {}
    /// Calls `changed` (from a thread of its own) whenever the network changes – an address or a link came or
    /// went – so network locations can be checked again at once. Call once per process.
    fn watch_network(&self, changed: Box<dyn Fn() + Send>);
    /// Runs a command-line tool in `dir` without a window and returns its standard output (blocking: workers only).
    /// Fails when the program cannot start or exits with an error.
    fn run_capture(&self, program: &str, args: &[&str], dir: &Path) -> io::Result<Vec<u8>>;
    /// A command-line program (`rsync`) in the `PATH` or, on Windows, where its usual builds install it.
    fn find_program(&self, name: &str) -> Option<PathBuf>;
    /// Makes `command` start without a console window (Windows); nothing elsewhere.
    fn hide_console(&self, _command: &mut std::process::Command) {}
    /// How the rsync build at `program` writes local paths (Cygwin's `/cygdrive/c/…`, MSYS2's `/c/…` on Windows).
    fn rsync_path_style(&self, _program: &Path) -> filemar_core::cloud::rsync::PathStyle {
        filemar_core::cloud::rsync::PathStyle::Native
    }
    /// Owner, permissions, version resource and signature of `path` (blocking: call from a worker).
    fn file_details(&self, path: &Path) -> FileDetails;
    /// Sets the Unix permission bits of `path` (where [`FileDetails::mode`] is known).
    fn set_permissions(&self, path: &Path, mode: u32) -> io::Result<()>;
    /// Starts `program` – a path, a program on the `PATH`, or a document / URL to open – with `args` in `dir`,
    /// without waiting for it; `elevated` asks for administrator rights ([`Capabilities::run_as_admin`]).
    fn launch(&self, program: &str, args: &[String], dir: &Path, elevated: bool) -> io::Result<()>;
    /// Opens the system's terminal in `dir` (Windows Terminal or PowerShell; the desktop's terminal emulator).
    /// Blocking only briefly (spawns): call it from a worker.
    fn open_terminal(&self, dir: &Path) -> io::Result<()>;
    /// Creates `link` pointing to `target`: a shell link (`.lnk`) where [`Capabilities::shell_links`], else a
    /// symbolic link. Blocking: call it from a worker.
    fn create_link(&self, target: &Path, link: &Path) -> io::Result<()>;
    /// Creates the symbolic link `link` to `target` ("Paste as link", link drops). Windows allows them only in
    /// Developer Mode or elevated; the error then says so. Blocking: call it from a worker.
    fn create_symlink(&self, target: &Path, link: &Path) -> io::Result<()>;
    /// The target of a shortcut file (Windows `.lnk`), so a shortcut to a folder opens that folder in filemar;
    /// `None` for other files (symbolic links are followed by the file system itself). Blocking: workers only.
    fn shortcut_target(&self, _link: &Path) -> Option<PathBuf> {
        None
    }
    /// Starts program `exe` as another user – the system asks for the account ([`Capabilities::run_as_admin`]).
    fn run_as_user(&self, exe: &Path) -> io::Result<()>;
    /// The process runs with administrator rights.
    fn is_elevated(&self) -> bool;

    // ---- Command line ---------------------------------------------------------------------------------------
    /// The command line after the program name, unsplit, where the system keeps it (Windows: Explorer's arguments
    /// are split at commas, not like the C runtime does); `None` where the split arguments are all there is.
    fn raw_command_line(&self) -> Option<String>;
    /// The folder of a shell location (`shell:Downloads`, `::{CLSID}`), `None` when it is no file system folder.
    fn shell_folder(&self, name: &str) -> Option<PathBuf>;
    /// Hands a command line filemar cannot show (Control Panel, Recycle Bin, …) unchanged to the system's file
    /// manager (Windows: explorer.exe); unsupported elsewhere.
    fn hand_off_command_line(&self, raw: &str) -> io::Result<()>;

    // ---- Clipboard ------------------------------------------------------------------------------------------
    /// Puts a file list on the clipboard; `cut` marks it for moving (paste then moves the files).
    fn set_clipboard_files(&self, paths: &[PathBuf], cut: bool) -> io::Result<()>;
    /// The file list on the clipboard, if there is one.
    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>>;

    // ---- Drag and drop, native menu (UI thread) -------------------------------------------------------------
    /// Drags `paths` out of the app while the primary pointer button is down, without making any window a drop
    /// target (GPUI is the drop target itself). Returns at once; `ended` follows. `Unsupported` where the
    /// platform cannot do it.
    fn start_file_drag(
        &self,
        _paths: &[PathBuf],
        _allowed: dnd::DropEffects,
        _ended: dnd::DragEnded,
    ) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// Shows the system's own context menu for `paths` (all in one folder) at screen position `at` (physical
    /// pixels) and runs the chosen entry ([`Capabilities::native_menu`]). Returns at once; the menu runs on its
    /// own thread.
    fn show_native_menu(&self, paths: &[PathBuf], parent: ParentWindow, at: (i32, i32)) -> io::Result<()>;

    /// Color of the thin border the system draws around `window` (Windows 11; the active tab's folder color);
    /// `None` = the system's default. Nothing where the system draws no such border.
    fn set_window_border_color(&self, _window: NativeWindow, _rgb: Option<[u8; 3]>) {}

    /// Maximizes `window`, or restores it when it is maximized. Returns `false` where the UI toolkit's own call
    /// already toggles (X11, Wayland), so the caller uses that.
    fn toggle_maximized(&self, _window: NativeWindow) -> bool {
        false
    }

    /// Starts moving or resizing `window` with the pressed left button, from a mouse-down handler on the UI
    /// thread. Returns `false` where the UI toolkit's own call does it (X11, Wayland), so the caller uses that.
    fn begin_window_drag(&self, _window: NativeWindow, _drag: WindowDrag) -> bool {
        false
    }

    /// Lets a UI toolkit's own drop target take virtual files (Outlook attachments, remote desktop files) as if
    /// they were files: they are written to a temporary folder on the drop (Windows). Call once per window on its
    /// UI thread after the toolkit registered its drop target; returns whether it worked.
    fn accept_virtual_files(&self, _window: NativeWindow) -> bool {
        false
    }

    /// Whether the system snaps windows (Windows: "Snap windows" in the multitasking settings; Win+Left / Win+Right
    /// and dragging against a screen edge do nothing without it). `None` where there is no such setting.
    fn window_snapping(&self) -> Option<bool> {
        None
    }

    /// Real input through the system, for the self-test: presses the keys (shortcut names: "win", "left", "f4")
    /// in order and lets them go, sent to the foreground window. `false` where the platform offers no such input.
    fn send_chord(&self, _keys: &[&str]) -> bool {
        false
    }

    /// Real input through the system, for the self-test: brings `window` to the front and clicks `count` times at
    /// `at` (physical pixels in its client area). `false` where the platform offers no such input.
    fn send_click(&self, _window: NativeWindow, _at: (i32, i32), _count: u32) -> bool {
        false
    }

    // ---- System previews ------------------------------------------------------------------------------------
    /// The system has a preview handler for `path` (Windows: a registered `IPreviewHandler`). Reads the registry:
    /// call it from a worker.
    fn has_preview_handler(&self, path: &Path) -> bool;
    /// A native preview host for `window` (on the UI thread, after the window was created); `repaint` is called
    /// when its state changes. `None` where the system has no preview handlers.
    fn attach_preview_host(&self, window: NativeWindow, repaint: Repaint)
    -> Option<Box<dyn preview_host::PreviewHost>>;

    // ---- Locations ------------------------------------------------------------------------------------------
    /// Sidebar locations: user folders, cloud folders, bookmarks, drives/mounts, network. Fast: never waits for
    /// a network server (reachability is checked separately).
    fn locations(&self) -> Vec<Location>;
    /// Only the drives / mounts and the network locations of [`Platform::locations`]: what the network monitor
    /// reads every round, without reading the user folders, cloud folders and bookmarks again. Fast as well.
    fn drive_locations(&self) -> Vec<Location>;
    /// The cloud folders of [`Platform::locations`] (sync clients: OneDrive, Nextcloud, Dropbox, the Cloud Files
    /// API's sync roots, …), read anew: what the network monitor reads when [`Platform::cloud_stamp`] changed.
    fn cloud_locations(&self) -> Vec<Location>;
    /// A number that changes when the sync clients' configuration changed; cheap (one `stat` per configuration
    /// file, on Windows the sync root registry key's last-write time).
    fn cloud_stamp(&self) -> u64;
    /// Folders pinned in the system's file manager (Explorer's Quick access; GTK bookmarks on Linux), for
    /// "Import from the system" in Settings → Favorites. Blocking: call it from a worker.
    fn system_pinned_folders(&self) -> Vec<PathBuf>;
    /// Size and free space of the volume holding `path`. May block on network paths.
    fn disk_space(&self, path: &Path) -> Option<DiskSpace>;

    // ---- Autostart and tray ---------------------------------------------------------------------------------
    /// Is filemar started at login?
    fn autostart_enabled(&self) -> bool;
    /// Starts `exe` (with [`AUTOSTART_SWITCH`]) at login, or removes the entry when `exe` is `None`.
    fn set_autostart(&self, exe: Option<&Path>) -> io::Result<()>;
    /// Folders open with `exe` by default (Windows: folders, drives and This PC; Linux: the `inode/directory` default).
    /// Reads the registry or `mimeapps.list`: call it from a worker.
    fn default_file_manager(&self, exe: &Path) -> bool;
    /// Makes `exe` the default for folders, or gives them back to the system's file manager with `None`.
    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()>;
    /// Shows a tray icon. `on_event` is called on a background thread. The icon disappears when the returned
    /// handle is dropped.
    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>>;

    // ---- Appearance -----------------------------------------------------------------------------------------
    /// The UI font: Iosevka (falling back to the desktop's sans-serif font) on Linux, Segoe UI Variable on
    /// Windows. May take ~10 ms (font lookup): cache the result.
    fn ui_font(&self) -> Option<FontFace>;
    /// The user's UI language as a locale name ("de-DE", "en_US.UTF-8"; "" if unknown). Cheap.
    fn ui_language(&self) -> String;
    /// The user's accent color, if the system has one. May block (D-Bus on Linux): call it from a worker.
    fn accent_colors(&self) -> Option<AccentColors>;

    // ---- Updates and diagnostics ----------------------------------------------------------------------------
    /// How filemar is installed; `None` when a package manager owns the program (it updates it, not filemar).
    fn installation(&self) -> Option<Installation>;
    /// Downloads `url` (https only, also after redirects) into `out`, checking `control` between chunks. Blocks:
    /// call it from a worker.
    fn download(&self, url: &str, out: &mut dyn io::Write, control: &filemar_core::control::Control) -> io::Result<()>;
    /// Memory use of this process in bytes: current and peak (working set / resident set).
    fn memory_usage(&self) -> Option<(u64, u64)>;
    /// Private memory of this process in bytes (what it allocated itself, without mapped files and libraries):
    /// Linux `RssAnon`, Windows the private working set. The self-test checks it against the memory budget.
    fn private_memory(&self) -> Option<u64>;
    /// Resident private memory in the mappings named `name` (Linux: `[anon:<name>]` in `/proc/self/smaps`, the
    /// name an allocator gives its arenas). `None` where mappings carry no names (Windows). The self-test reads
    /// filemar's own heap this way, apart from the GPU driver's memory.
    fn named_memory(&self, name: &str) -> Option<u64>;
    /// Keeps the process' memory small (called first thing in `main`): on Linux, no transparent huge pages – with
    /// THP "always", every touched 4 KiB of the allocator's arenas can pull in a 2 MiB page. Nothing on Windows.
    fn limit_memory(&self);

    // ---- Embedded shells ------------------------------------------------------------------------------------
    /// Installed shells, the default one first. Looks at the disk: call it from a worker.
    fn shells(&self) -> Vec<filemar_core::terminal::shell::ShellInfo>;
    /// Starts `shell` in a pseudo terminal of `size` with the working folder `dir`. Call it from a worker.
    fn spawn_shell(
        &self,
        shell: &filemar_core::terminal::shell::ShellInfo,
        dir: &Path,
        size: pty::PtySize,
    ) -> io::Result<pty::SpawnedPty>;
}

/// Command line switch added to the autostart entry, so the app knows it was started at login.
pub const AUTOSTART_SWITCH: &str = "--autostart";

/// Command line switch of a restart (e.g. with administrator rights): wait for the running instance to quit and take
/// its place instead of handing the arguments to it.
pub const RESTART_SWITCH: &str = "--wait-instance";

/// The implementation for the platform filemar was built for.
pub fn current() -> &'static dyn Platform {
    #[cfg(windows)]
    return &windows::WindowsPlatform;
    #[cfg(target_os = "linux")]
    return &linux::LinuxPlatform;
}

/// Runs `command` with `args` in `dir` and returns its standard output (shared by the platforms' `run_capture`).
fn capture(mut command: std::process::Command, args: &[&str], dir: &Path) -> io::Result<Vec<u8>> {
    use std::process::Stdio;
    let output = command.args(args).current_dir(dir).stdin(Stdio::null()).stderr(Stdio::piped()).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(io::Error::other(if message.is_empty() { output.status.to_string() } else { message }))
    }
}
