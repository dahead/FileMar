//! Linux implementation of the [`Platform`] trait.

mod accent;
mod areas_files;
mod areas_programs;
mod attributes;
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
mod shell;
mod shell_folders;
mod tags;
pub(crate) mod temp_folder;
mod terminal;
mod thumbnailer_sandbox;
mod thumbnailers;
mod thumbnails;
mod trash_room;
mod tray;
mod udisks;
mod update;
mod xdg;

use crate::{Capabilities, ParentWindow, Platform};
use filemar_core::dir_reader::DirReader;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use filemar_core::place::LocalPath;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) use dir_reader::LinuxDirReader;

pub(crate) struct LinuxPlatform;

impl Platform for LinuxPlatform {
    fn name(&self) -> &'static str {
        "Linux"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            run_as_admin: false,
            open_with_dialog: false,
            trash_name: tr_mark!("common.trash"),
            native_menu: false,
            shell_links: false,
            system_border: false,
            system_caption: false,
            mount_volumes: true,
            connect_server: true,
            drive_letters: false,
            preview_handlers: false,
            slash_share_lists: false,
        }
    }

    fn path_case(&self) -> PathCase {
        PathCase::Sensitive
    }

    fn name_rules(&self) -> NameRules {
        NameRules::POSIX
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        Arc::new(LinuxDirReader)
    }

    fn files(&self) -> Arc<dyn filemar_core::file_ops::Files> {
        Arc::new(files::LinuxFiles)
    }

    fn attributes(&self) -> Arc<dyn filemar_core::file_ops::attrs::Attributes> {
        Arc::new(attributes::UnixAttributes)
    }

    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore> {
        Arc::new(tags::XattrTags)
    }

    fn trash_bin(&self) -> &dyn crate::TrashBin {
        self
    }

    fn icons(&self) -> &dyn crate::Icons {
        self
    }

    fn launcher(&self) -> &dyn crate::Launcher {
        self
    }

    fn clipboard(&self) -> &dyn crate::Clipboard {
        self
    }

    fn places(&self) -> &dyn crate::Places {
        self
    }

    fn network(&self) -> &dyn crate::Network {
        self
    }

    fn items(&self) -> &dyn crate::Items {
        self
    }

    fn system(&self) -> &dyn crate::System {
        self
    }

    fn shells(&self) -> &dyn crate::Shells {
        self
    }

    fn has_preview_handler(&self, _path: &LocalPath) -> bool {
        false
    }
}

impl crate::WindowChrome for LinuxPlatform {
    fn show_native_menu(&self, _paths: &[PathBuf], _parent: ParentWindow, _at: (i32, i32)) -> io::Result<()> {
        Err(crate::unsupported())
    }

    fn attach_preview_host(
        &self,
        _window: crate::NativeWindow,
        _repaint: crate::Repaint,
    ) -> Option<Box<dyn crate::preview_host::PreviewHost>> {
        None
    }
}

/// An "unsupported" error with the translated text of message id `id`.
fn unsupported(id: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_core::i18n::t(id))
}
