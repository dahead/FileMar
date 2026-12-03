//! Linux implementation of the [`Platform`] trait.

mod accent;
mod areas_files;
mod areas_programs;
mod autostart;
mod clipboard;
mod connect;
mod default_fm;
mod desktop_entry;
mod details;
mod dir_reader;
mod files;
mod folder_programs;
mod fonts;
mod icons;
pub(crate) mod local_socket;
mod locations;
mod mime;
mod mime_magic;
mod netwatch;
mod pty;
mod read;
mod shell;
mod shell_folders;
mod spawn;
mod tags;
pub(crate) mod temp_folder;
mod terminal;
mod thumb_cache;
mod thumbnailer_sandbox;
mod thumbnailers;
mod thumbnails;
mod trash_room;
mod tray;
mod udisks;
mod update;
mod xdg;

use crate::areas::Platform;
use crate::types::Capabilities;
use filemar_fs::listing::DirReader;
use filemar_fs::path::NameRules;
use filemar_fs::path::PathCase;
use std::io;
use std::sync::Arc;

pub(crate) use dir_reader::LinuxDirReader;

pub(crate) struct LinuxPlatform;

impl Platform for LinuxPlatform {
    fn name(&self) -> &'static str {
        "Linux"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            open_with_dialog: false,
            trash_name: filemar_i18n::tr_mark!("common.trash"),
            shell_links: false,
            system_border: false,
            system_caption: false,
            slash_share_lists: dir_reader::PLACE_RULES.slash_share_lists,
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
        Arc::new(files::LinuxFiles)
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

/// An "unsupported" error with the translated text of message id `id`.
fn unsupported(id: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_i18n::t(id))
}
