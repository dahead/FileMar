//! Windows implementation of the [`Platform`] trait.

mod areas_files;
mod areas_programs;
mod attributes;
mod autostart;
mod border;
mod clipboard;
mod context_menu;
mod default_fm;
mod details;
mod dir_reader;
mod dnd;
mod drive_watch;
mod drives;
mod eject;
mod explorer_args;
mod files;
mod folder_programs;
mod fonts;
mod gdi;
mod icons;
mod links;
pub(crate) mod local_socket;
mod locations;
mod netwatch;
mod network;
mod pidl;
mod pins;
mod pipe_security;
mod place_icons;
mod preview_host;
mod pty;
mod pty_tree;
mod recycle;
mod registry;
mod shell;
mod sync_roots;
mod tags;
pub(crate) mod temp_folder;
mod trash_room;
mod tray;
mod update;
mod util;

use crate::dnd::DragEnded;
use crate::{Capabilities, NativeWindow, ParentWindow, Platform};
use filemar_core::dir_reader::DirReader;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use filemar_core::place::LocalPath;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) use dir_reader::WindowsDirReader;

pub(crate) struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn name(&self) -> &'static str {
        "Windows"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            open_with_dialog: true,
            trash_name: tr_mark!("common.recycle_bin"),
            shell_links: true,
            system_border: true,
            system_caption: true,
            slash_share_lists: true,
        }
    }

    fn path_case(&self) -> PathCase {
        PathCase::Insensitive
    }

    fn name_rules(&self) -> NameRules {
        NameRules::WINDOWS
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        Arc::new(WindowsDirReader)
    }

    fn files(&self) -> Arc<dyn filemar_core::file_ops::Files> {
        Arc::new(files::WindowsFiles)
    }

    fn attributes(&self) -> Arc<dyn filemar_core::file_ops::attrs::Attributes> {
        Arc::new(attributes::WindowsAttributes)
    }

    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore> {
        Arc::new(tags::StreamTags)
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

    fn volumes(&self) -> Option<&dyn crate::Volumes> {
        None
    }

    fn previews(&self) -> Option<&dyn crate::Previews> {
        Some(self)
    }
}

impl crate::Previews for WindowsPlatform {
    fn has_preview_handler(&self, path: &LocalPath) -> bool {
        preview_host::handler_for(path).is_some()
    }
}

impl crate::NativeMenu for WindowsPlatform {
    fn show_native_menu(&self, paths: &[PathBuf], parent: ParentWindow, at: (i32, i32)) -> io::Result<()> {
        context_menu::show(paths, parent, at)
    }
}

impl crate::PreviewHost for WindowsPlatform {
    fn attach_preview_host(
        &self,
        window: NativeWindow,
        repaint: crate::Repaint,
    ) -> Option<Box<dyn crate::preview_host::NativePreview>> {
        preview_host::Host::attach(window, repaint).map(|h| Box::new(h) as Box<dyn crate::preview_host::NativePreview>)
    }
}

impl crate::WindowChrome for WindowsPlatform {
    fn start_file_drag(&self, paths: &[PathBuf], allowed: crate::dnd::DropEffects, ended: DragEnded) -> io::Result<()> {
        dnd::start_file_drag(paths, allowed, ended)
    }

    fn native_menu(&self) -> Option<&dyn crate::NativeMenu> {
        Some(self)
    }

    fn preview_host(&self) -> Option<&dyn crate::PreviewHost> {
        Some(self)
    }

    fn set_window_border_color(&self, window: NativeWindow, rgb: Option<[u8; 3]>) {
        border::set_window_border_color(window, rgb);
    }

    fn toggle_maximized(&self, window: NativeWindow) -> bool {
        border::toggle_maximized(window)
    }

    fn begin_window_drag(&self, window: NativeWindow, drag: crate::WindowDrag) -> bool {
        border::begin_window_drag(window, drag)
    }

    fn accept_virtual_files(&self, window: NativeWindow) -> bool {
        dnd::accept_virtual_files(window)
    }
}
