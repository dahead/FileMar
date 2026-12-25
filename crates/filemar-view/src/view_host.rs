//! The views' ports to the app (dependency inversion): what a view needs of the app – the general settings as the
//! views read them and their own sections, the recently visited folders and opened files, shortcut labels, the cut items, the tag index, where paths lie, the icon cache, how this system reads folders,
//! compares paths, decodes videos, the program's one audio player and how much its trash takes – it asks a [`ViewHost`], which the app implements once and hands to every list. The views name no app module; the app adapts.

use super::view_cmd::WindowCmd;
use super::view_prefs::ViewPrefs;
use crate::columns::ColumnRegistry;
use filemar_core::folder_colors::Rgb;
use filemar_core::navigation::{RecentFiles, RecentPlaces};
use filemar_core::tags::ItemTags;
use filemar_core::view_sections::ViewSections;
use filemar_fs::control::Control;
use filemar_fs::listing::{Attrs, DirReader, Ext, FileType, ItemKind, Listing};
use filemar_fs::path::{LocalPath, PathCase, Place};
use filemar_fs::transfer::TrashRoom;
use filemar_platform::PlaceIcon;
use gpui::{App, EntityId, Window};
use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::sync::Arc;

pub use crate::icon::{Icon, IconGeneration, ItemAt, LocalItem, PlacesIn, ThumbStamp, Thumbnail};
pub use filemar_audio::player::{Audio, Failure, NowPlaying, Phase, PlayerState};
pub use filemar_audio::{AudioError, TrackPosition, Volume};
pub use filemar_platform::video::{
    FrameSize, StillCount, Storyboard, VideoDecoder, VideoError, VideoFacts, VideoFrame, VideoPosition, VideoStream,
};
pub use filemar_platform::{Location, LocationKind, Videos};

/// What a view needs from the app. One value for the whole process (`&'static`, shared with the views' worker
/// threads, which ask the tag index).
pub trait ViewHost: Sync {
    /// The general settings as the views read them; a view hears of a change through
    /// `ViewLife::settings_changed`.
    fn prefs<'a>(&self, cx: &'a App) -> &'a ViewPrefs;

    /// The views' own sections of the settings, read-only: a view reads its own with its `Section`.
    fn view_sections<'a>(&self, cx: &'a App) -> &'a ViewSections;

    /// Changes the views' sections of the settings (each view its own, through its `ViewSection`) when `f` returns
    /// `true`; they are saved and every window follows them.
    fn change_views(&self, cx: &mut App, f: &mut dyn FnMut(&mut ViewSections) -> bool) -> bool;

    /// The recently visited folders, newest first.
    fn recent_folders<'a>(&self, cx: &'a App) -> &'a RecentPlaces;

    /// The files opened from filemar last, newest first.
    fn recent_files<'a>(&self, cx: &'a App) -> &'a RecentFiles;

    /// The sidebar's locations (empty while they are still being read).
    fn locations<'a>(&self, cx: &'a App) -> &'a [Location];

    /// The user's home folder; `None` while the locations are not known yet.
    fn home(&self, cx: &App) -> Option<LocalPath> {
        self.locations(cx).iter().find(|location| location.kind == LocationKind::Home).map(|home| home.path.clone())
    }

    /// The shortcut of `cmd` as the user reads it (the user's own binding first), if it has one.
    fn shortcut_label(&self, cmd: WindowCmd, cx: &App) -> Option<String>;

    /// The items cut to the clipboard, if any were.
    fn cut_marks<'a>(&self, cx: &'a App) -> Option<CutMarks<'a>>;

    /// The subfolders of `folder` that are places with an icon of their own (user folders, mount points).
    fn places_in(&self, folder: &LocalPath, cx: &App) -> PlacesIn;

    /// The tagged items below `folder` as the tag index knows them. Blocking: worker threads only.
    fn tags_under(&self, folder: LocalPath) -> Vec<(LocalPath, ItemTags)>;

    /// This system's reader of local folders, for a view's worker threads.
    fn dir_reader(&self) -> Arc<dyn DirReader>;

    /// Reads the items of `folder` on this computer, inside an archive or on a server; ends early once `control` is
    /// cancelled. A virtual place is not found, a server the user has to log in to first denies access. Blocking:
    /// worker threads only.
    fn list_folder(&self, folder: &Place, control: &Control) -> io::Result<Listing>;

    /// The place the item at `item` of kind `kind` opens as when it is entered: a folder, or an archive file that
    /// opens as one; `None` for any other file. No I/O.
    fn opens_as(&self, item: &Place, kind: ItemKind) -> Option<Place>;

    /// How this system compares paths (whether case counts).
    fn path_case(&self) -> PathCase;

    /// How much room the trash has for `path`. Blocking: worker threads only.
    fn trash_room(&self, path: &LocalPath) -> TrashRoom;

    /// This system's video decoding, for a view's worker threads. Blocking: worker threads only.
    fn videos(&self) -> &'static dyn Videos;

    /// The program's one audio player: what a view starts there plays on whatever the view does next, and ends
    /// what another window started. Its calls return at once.
    fn audio(&self) -> &'static dyn Audio;

    /// Calls `f` with the icon cache (made on first use).
    fn icons(&self, cx: &mut App, f: &mut dyn FnMut(&mut (dyn ItemIcons + 'static), &mut App));

    /// The registered columns of the details view.
    fn columns(&self) -> &'static ColumnRegistry;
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
    /// Whoever asked with `generation` went away.
    fn release(&mut self, generation: IconGeneration);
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
    fn thumbnail(&mut self, item: LocalItem, stamp: ThumbStamp, px: u32, generation: IconGeneration) -> Thumbnail;
    /// The time since when the window being drawn holds back the icons that arrive, while they still come into view.
    fn coming_since(&self) -> Option<f64>;
    /// The view of `generation` shows files' thumbnails at `px`, told by a paint that asks for none there (only
    /// folders in view): the size thumbnails made ahead are made at.
    fn shows_thumbnails_at(&mut self, px: u32, generation: IconGeneration);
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
