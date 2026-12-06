//! Why a call into the system failed where the system itself gives no error of its own: one variant per reason,
//! carried inside the `io::Error` the platform's calls return (its kind chosen per reason) and worded where shown.

use filemar_i18n::t;
use std::fmt;
use std::io;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformError {
    /// This system cannot do it at all.
    NotSupported,
    /// No "Open with" dialog on this desktop.
    NoOpenWithDialog,
    /// No file manager to hand a folder over to.
    NoFileManagerHandOff,
    /// The system connects its network folders again itself.
    SystemReconnects,
    /// Unix permissions do not exist on this system.
    NoUnixPermissions,
    NotRegularFile,
    NoTerminalEmulator,
    /// A desktop entry names no program to start.
    DesktopEntryNoCommand,
    DeviceNotFound,
    /// The text is no drive letter.
    NotDriveLetter,
    /// The path is no drive.
    NotADrive,
    /// The drive is in use: files on it are open.
    DriveInUse,
    /// Mounting a share failed: the mount tool's last words, if it said anything.
    MountFailed(Option<String>),
    ServerNoAnswer,
    WrongLogin,
    /// The mounted share has no folder on this computer.
    ShareNotLocal,
    NoSshAgent,
    ClipboardNoAnswer,
    /// Another program keeps the clipboard.
    ClipboardTaken,
    /// The system menu was asked for no items.
    NoItems,
    ContextMenuUnavailable,
    /// Windows refuses symbolic links without the privilege (or developer mode).
    SymlinkPrivilege,
    ConsoleUnusable,
    TrayThreadEnded,
    TrayIconFailed,
    NothingToDrag,
    /// A drag is running already.
    DragRunning,
    /// The program that offered dropped files no longer has them.
    DroppedFilesGone,
    DroppedFileUnreadable,
    /// The thread writing dropped files crashed.
    DroppedFilesWriteCrashed,
}

impl PlatformError {
    fn kind(&self) -> io::ErrorKind {
        use PlatformError as E;
        match self {
            E::NotSupported
            | E::NoOpenWithDialog
            | E::NoFileManagerHandOff
            | E::SystemReconnects
            | E::NoUnixPermissions => io::ErrorKind::Unsupported,
            E::NotRegularFile | E::NotDriveLetter | E::NotADrive | E::NoItems | E::NothingToDrag => {
                io::ErrorKind::InvalidInput
            }
            E::NoTerminalEmulator | E::DeviceNotFound | E::NoSshAgent => io::ErrorKind::NotFound,
            E::ServerNoAnswer | E::ClipboardNoAnswer => io::ErrorKind::TimedOut,
            E::WrongLogin | E::SymlinkPrivilege => io::ErrorKind::PermissionDenied,
            E::DragRunning => io::ErrorKind::ResourceBusy,
            E::DesktopEntryNoCommand
            | E::DriveInUse
            | E::MountFailed(_)
            | E::ShareNotLocal
            | E::ClipboardTaken
            | E::ContextMenuUnavailable
            | E::ConsoleUnusable
            | E::TrayThreadEnded
            | E::TrayIconFailed
            | E::DroppedFilesGone
            | E::DroppedFileUnreadable
            | E::DroppedFilesWriteCrashed => io::ErrorKind::Other,
        }
    }
}

impl From<PlatformError> for io::Error {
    fn from(e: PlatformError) -> Self {
        io::Error::new(e.kind(), e)
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use PlatformError as E;
        let text = match self {
            E::NotSupported => t("common.not_supported_system"),
            E::NoOpenWithDialog => t("platform.no_open_with_dialog"),
            E::NoFileManagerHandOff => t("platform.no_file_manager_hand_off"),
            E::SystemReconnects => t("platform.system_reconnects_network"),
            E::NoUnixPermissions => t("platform.no_unix_permissions"),
            E::NotRegularFile => t("common.not_regular_file"),
            E::NoTerminalEmulator => t("platform.no_terminal_emulator"),
            E::DesktopEntryNoCommand => t("platform.desktop_entry_no_command"),
            E::DeviceNotFound => t("platform.device_not_found"),
            E::NotDriveLetter => t("connect.not_drive_letter"),
            E::NotADrive => t("platform.not_a_drive"),
            E::DriveInUse => t("platform.drive_use_close_files"),
            E::MountFailed(Some(said)) => said,
            E::MountFailed(None) => t("platform.mount_failed"),
            E::ServerNoAnswer => t("platform.server_does_not_answer"),
            E::WrongLogin => t("platform.wrong_user_name_password"),
            E::ShareNotLocal => t("platform.share_has_no_local"),
            E::NoSshAgent => t("platform.no_ssh_agent"),
            E::ClipboardNoAnswer => t("platform.clipboard_no_answer"),
            E::ClipboardTaken => t("clipboard.could_not_take_over"),
            E::NoItems => t("platform.no_items"),
            E::ContextMenuUnavailable => t("platform.context_menu_unavailable"),
            E::SymlinkPrivilege => t("platform.windows_creates_symbolic_links"),
            E::ConsoleUnusable => t("terminal.console_unusable"),
            E::TrayThreadEnded => t("platform.tray_thread_ended"),
            E::TrayIconFailed => t("platform.tray_icon_cannot_created"),
            E::NothingToDrag => t("platform.nothing_to_drag"),
            E::DragRunning => t("platform.drag_running"),
            E::DroppedFilesGone => t("platform.dropped_files_gone"),
            E::DroppedFileUnreadable => t("platform.dropped_file_unreadable"),
            E::DroppedFilesWriteCrashed => t("platform.dropped_files_write_crashed"),
        };
        f.write_str(text)
    }
}

impl std::error::Error for PlatformError {}
