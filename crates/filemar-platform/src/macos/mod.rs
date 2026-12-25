//! macOS implementation of the [`Platform`] trait: listing folders, places, opening files and starting programs, the
//! embedded shells, videos through an installed `ffmpeg`, and what the Finder shares: tags, icons, thumbnails, the
//! clipboard, the trash and volumes, and filemar's place in the system: accent color, language, the icon in the menu
//! bar, starting at login and network drives.

mod accent;
mod accounts;
mod admin_script;
mod alias;
mod applications;
mod areas_files;
mod areas_programs;
mod autostart;
mod clipboard;
mod cloud_storage;
mod connect;
mod content_copy;
mod dir_reader;
mod ffmpeg_host;
mod ffmpeg_sandbox;
mod file_url;
mod finder_favorites;
mod icons;
mod installation;
mod language;
mod locations;
mod mounts;
mod netwatch;
mod opener;
mod origins;
mod pixels;
mod plist;
mod privacy;
mod programs;
mod pty;
mod session_restart;
pub(crate) mod sockets;
mod tags;
mod thumbnails;
mod trash;
mod tray;
mod volumes;

use crate::areas::Platform;
use crate::types::Capabilities;
use crate::unix::ffmpeg::FfmpegVideos;
use crate::unix::files::UnixFiles;
use filemar_fs::listing::DirReader;
use filemar_fs::path::{NameRules, PathCase};
use std::sync::Arc;

pub(crate) struct MacPlatform;

impl Platform for MacPlatform {
    fn name(&self) -> &'static str {
        "macOS"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: crate::types::Os::MacOs,
            open_with_dialog: false,
            trash_name: crate::types::TrashName::Trash,
            shortcut: crate::types::LinkKind::Symlink,
            system_border: false,
            system_caption: false,
            caption_buttons: crate::types::CaptionButtons::SystemLeft,
            menu_bar: crate::types::MenuBarPlace::System,
            slash_share_lists: false,
        }
    }

    /// As volumes are formatted by default; APFS can also tell upper from lower case.
    fn path_case(&self) -> PathCase {
        PathCase::Insensitive
    }

    fn name_rules(&self) -> NameRules {
        NameRules::Posix
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        Arc::new(dir_reader::MacDirReader)
    }

    fn files(&self) -> Arc<dyn filemar_fs::vfs::Files> {
        Arc::new(UnixFiles(content_copy::CopyfileCopy))
    }

    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore> {
        Arc::new(tags::FinderTags)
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
        &FfmpegVideos(ffmpeg_host::InstalledFfmpeg)
    }

    fn volumes(&self) -> Option<&dyn crate::areas::Volumes> {
        Some(self)
    }

    fn previews(&self) -> Option<&dyn crate::areas::Previews> {
        None
    }
}

impl crate::areas::WindowChrome for MacPlatform {
    fn native_menu(&self) -> Option<&dyn crate::areas::NativeMenu> {
        None
    }

    fn preview_host(&self) -> Option<&dyn crate::areas::PreviewHost> {
        None
    }
}
