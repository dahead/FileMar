//! Windows implementation of the [`Platform`] trait.

mod areas_files;
mod areas_programs;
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
mod hdrop;
mod icons;
mod links;
pub(crate) mod local_socket;
mod locations;
mod media_foundation;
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

use crate::areas::Platform;
use crate::dnd::DragEnded;
use crate::types::{Capabilities, ParentWindow};
use crate::window::NativeWindow;
use filemar_fs::listing::DirReader;
use filemar_fs::path::LocalPath;
use filemar_fs::path::NameRules;
use filemar_fs::path::PathCase;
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
            os: crate::types::Os::Windows,
            open_with_dialog: true,
            trash_name: crate::types::TrashName::RecycleBin,
            shortcut: crate::types::LinkKind::ShellLink,
            system_border: true,
            system_caption: true,
            caption_buttons: crate::types::CaptionButtons::App,
            menu_bar: crate::types::MenuBarPlace::Window,
            draws_spaces: true,
            slash_share_lists: true,
        }
    }

    fn path_case(&self) -> PathCase {
        PathCase::Insensitive
    }

    fn name_rules(&self) -> NameRules {
        NameRules::Windows
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        Arc::new(WindowsDirReader)
    }

    fn files(&self) -> Arc<dyn filemar_fs::vfs::Files> {
        Arc::new(files::WindowsFiles)
    }

    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore> {
        Arc::new(tags::StreamTags)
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
        &media_foundation::MediaFoundationVideos
    }

    fn volumes(&self) -> Option<&dyn crate::areas::Volumes> {
        None
    }

    fn previews(&self) -> Option<&dyn crate::areas::Previews> {
        Some(self)
    }
}

impl crate::areas::Previews for WindowsPlatform {
    fn has_preview_handler(&self, path: &LocalPath) -> bool {
        preview_host::handler_for(path).is_some()
    }
}

impl crate::areas::NativeMenu for WindowsPlatform {
    fn show_native_menu(
        &self,
        paths: &[PathBuf],
        parent: Option<ParentWindow>,
        at: crate::types::PhysicalPoint,
    ) -> io::Result<()> {
        context_menu::show(paths, parent, at)
    }
}

impl crate::areas::PreviewHost for WindowsPlatform {
    fn attach_preview_host(
        &self,
        window: NativeWindow,
        repaint: crate::window::Repaint,
    ) -> Option<Box<dyn crate::preview_host::NativePreview>> {
        preview_host::Host::attach(window, repaint).map(|h| Box::new(h) as Box<dyn crate::preview_host::NativePreview>)
    }
}

impl crate::areas::WindowChrome for WindowsPlatform {
    fn start_file_drag(&self, paths: &[PathBuf], allowed: crate::dnd::DropEffects, ended: DragEnded) -> io::Result<()> {
        dnd::start_file_drag(paths, allowed, ended)
    }

    fn native_menu(&self) -> Option<&dyn crate::areas::NativeMenu> {
        Some(self)
    }

    fn preview_host(&self) -> Option<&dyn crate::areas::PreviewHost> {
        Some(self)
    }

    fn set_window_border_color(&self, window: NativeWindow, color: Option<filemar_core::folder_colors::Rgb>) {
        border::set_window_border_color(window, color);
    }

    fn toggle_maximized(&self, window: NativeWindow) -> crate::types::Handled {
        border::toggle_maximized(window)
    }

    fn begin_window_drag(&self, window: NativeWindow, drag: crate::window::WindowDrag) -> crate::types::Handled {
        border::begin_window_drag(window, drag)
    }

    fn accept_virtual_files(&self, window: NativeWindow) -> bool {
        dnd::accept_virtual_files(window)
    }
}
