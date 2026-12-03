//! The views' ports to the app (dependency inversion): what a view needs of the app – the settings and the session,
//! shortcut labels, the cut items, the tag index, where paths lie, the icon cache – it asks a [`ViewHost`], which the
//! app implements once and hands to every list. The views name no app module; the app adapts.

use super::view_cmd::ViewCmd;
use filemar_core::folder_colors::Rgb;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::view_sections::ViewSections;
use filemar_fs::listing::{Attrs, Ext, FileType, ItemKind};
use filemar_fs::path::{LocalPath, PlaceKind};
use filemar_platform::{Location, PlaceIcon};
use gpui::{App, EntityId, Window};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub use crate::icon::{Icon, IconGeneration, ItemAt, LocalItem, ThumbStamp};

/// What a view needs from the app. One value for the whole process (`&'static`, shared with the views' worker
/// threads, which ask the tag index).
pub trait ViewHost: Sync {
    fn settings<'a>(&self, cx: &'a App) -> &'a Settings;

    /// Changes with every settings change: a view compares it to follow the settings.
    fn settings_version(&self, cx: &App) -> u64;

    /// Changes the views' sections of the settings (each view its own, through its `ViewSection`) when `f` returns
    /// `true`; they are saved and every window follows them.
    fn change_views(&self, cx: &mut App, f: &mut dyn FnMut(&mut ViewSections) -> bool) -> bool;

    fn session<'a>(&self, cx: &'a App) -> &'a Session;

    /// The sidebar's locations (empty while they are still being read).
    fn locations<'a>(&self, cx: &'a App) -> &'a [Location];

    /// The shortcut of `cmd` as the user reads it (the user's own binding first), if it has one.
    fn shortcut_label(&self, cmd: ViewCmd, cx: &App) -> Option<String>;

    /// The items cut to the clipboard, if any were.
    fn cut_marks<'a>(&self, cx: &'a App) -> Option<CutMarks<'a>>;

    /// The tagged items below `folder` as the tag index knows them (path, stored value). Blocking: worker threads
    /// only.
    fn tags_under(&self, folder: PathBuf) -> Vec<(PathBuf, String)>;

    /// Whether filemar browses a file of this name as a folder (an archive).
    fn is_archive_name(&self, name: &str) -> bool;

    /// What kind of place `path` is (local, inside an archive, on a server, virtual).
    fn place_kind(&self, path: &Path) -> PlaceKind;

    /// `path` as a file on this computer; `None` on a server, inside an archive and in virtual places.
    fn local_path(&self, path: &Path) -> Option<LocalPath>;

    /// Calls `f` with the icon cache (made on first use).
    fn icons(&self, cx: &mut App, f: &mut dyn FnMut(&mut (dyn ItemIcons + 'static), &mut App));
}

/// The items cut to the clipboard: names in one folder, and a version that changes with every cut.
#[derive(Clone, Copy)]
pub struct CutMarks<'a> {
    pub folder: &'a Path,
    pub names: &'a HashSet<String>,
    pub version: u64,
}

/// The icon cache as the views use it: icons, thumbnails and type names by size in pixels, and the wait for those
/// still being made.
pub trait ItemIcons {
    /// A new generation for a folder's item icons (the old one, if any, is released).
    fn new_folder(&mut self, old: Option<IconGeneration>) -> IconGeneration;
    /// Whether an icon asked for since the last call was not ready (then the caller waits for it).
    fn take_missed(&mut self) -> bool;
    /// List `list` repaints when the icons it missed arrive.
    fn wait(&mut self, list: EntityId);
    /// Gives the images of evicted icons back to the window.
    fn drop_evicted(&mut self, window: &mut Window, cx: &App);
    fn type_icon(&mut self, ty: &FileType, px: u32) -> Option<Icon>;
    /// Whether items of this type have an icon of their own (executables, shortcuts, folders with a custom icon),
    /// which [`ItemIcons::item_icon`] reads.
    fn needs_item_icon(&self, ext: Option<&Ext>, kind: ItemKind, attrs: Attrs) -> bool;
    fn item_icon(&mut self, item: LocalItem, px: u32, generation: IconGeneration) -> Option<Icon>;
    fn thumbnail(&mut self, item: LocalItem, stamp: ThumbStamp, px: u32, generation: IconGeneration) -> Option<Icon>;
    fn folder_icon(&mut self, color: Rgb, px: u32) -> Option<Icon>;
    fn place_icon(&mut self, place: PlaceIcon, at: ItemAt, px: u32) -> Option<Icon>;
    /// The system's name of a file type ("Text Document").
    fn type_name(&mut self, ty: &FileType) -> Option<&str>;
}

/// Calls `f` with the icon cache through `host` and returns what it returns (the default if the host did not call it).
pub fn with_icons<R: Default>(
    host: &dyn ViewHost,
    cx: &mut App,
    f: impl FnOnce(&mut (dyn ItemIcons + 'static), &mut App) -> R,
) -> R {
    let (mut f, mut result) = (Some(f), None);
    host.icons(cx, &mut |icons, cx| {
        if let Some(f) = f.take() {
            result = Some(f(icons, cx));
        }
    });
    result.unwrap_or_default()
}
