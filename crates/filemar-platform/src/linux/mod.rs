//! Linux implementation of the [`Platform`] trait.

mod accent;
mod accounts;
mod areas_files;
mod areas_programs;
mod autostart;
mod clipboard;
mod cloud_mounts;
mod connect;
mod content_copy;
mod default_fm;
mod desktop_entry;
mod dir_reader;
mod ffmpeg_host;
mod folder_programs;
mod fonts;
mod icons;
mod installation;
mod locations;
mod mime;
mod mime_magic;
mod mount_table;
mod netwatch;
mod onedrive_client;
mod open_vfs;
mod polkit;
mod pty;
mod read;
mod session_restart;
mod shell;
mod shell_folders;
pub(crate) mod sockets;
mod tags;
mod terminal;
mod thumb_cache;
mod thumbnailer_sandbox;
mod thumbnailers;
mod thumbnails;
mod trash_room;
mod tray;
mod udisks;
mod user_dirs;
mod xdg;

use crate::areas::Platform;
use crate::types::Capabilities;
use crate::unix::ffmpeg::FfmpegVideos;
use crate::unix::files::UnixFiles;
use filemar_fs::listing::DirReader;
use filemar_fs::path::NameRules;
use filemar_fs::path::PathCase;
use std::sync::Arc;

pub(crate) use dir_reader::LinuxDirReader;

pub(crate) struct LinuxPlatform;

impl Platform for LinuxPlatform {
    fn name(&self) -> &'static str {
        "Linux"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: crate::types::Os::Linux,
            open_with_dialog: false,
            trash_name: crate::types::TrashName::Trash,
            shortcut: crate::types::LinkKind::Symlink,
            system_border: false,
            system_caption: false,
            caption_buttons: crate::types::CaptionButtons::App,
            menu_bar: crate::types::MenuBarPlace::Window,
            slash_share_lists: false,
        }
    }

    fn path_case(&self) -> PathCase {
        PathCase::Sensitive
    }

    fn name_rules(&self) -> NameRules {
        NameRules::Posix
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        Arc::new(LinuxDirReader)
    }

    fn files(&self) -> Arc<dyn filemar_fs::vfs::Files> {
        Arc::new(UnixFiles(content_copy::KernelCopy))
    }

    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore> {
        Arc::new(tags::XattrTags)
    }

    fn trash_bin(&self) -> &dyn crate::areas::TrashBin {
        self
    }

    fn icons(&self) -> &dyn crate::areas::Icons {
        self
    }

    fn launcher(&self) -> &dyn crate::areas::Launcher {
        self
    }

    fn clipboard(&self) -> &dyn crate::areas::Clipboard {
        self
    }

    fn places(&self) -> &dyn crate::areas::Places {
        self
    }

    fn network(&self) -> &dyn crate::areas::Network {
        self
    }

    fn items(&self) -> &dyn crate::areas::Items {
        self
    }

    fn system(&self) -> &dyn crate::areas::System {
        self
    }

    fn shells(&self) -> &dyn crate::areas::Shells {
        self
    }

    fn videos(&self) -> &dyn crate::areas::Videos {
        &FfmpegVideos(ffmpeg_host::SandboxedFfmpeg)
    }

    fn volumes(&self) -> Option<&dyn crate::areas::Volumes> {
        Some(self)
    }

    fn previews(&self) -> Option<&dyn crate::areas::Previews> {
        None
    }
}

impl crate::areas::WindowChrome for LinuxPlatform {
    fn native_menu(&self) -> Option<&dyn crate::areas::NativeMenu> {
        None
    }

    fn preview_host(&self) -> Option<&dyn crate::areas::PreviewHost> {
        None
    }
}
