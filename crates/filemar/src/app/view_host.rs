//! The app's side of the views' port ([`ViewHost`]): the views' preferences and sections, the recent folders and files and the locations from their stores,
//! shortcut labels from the keymap, the cut items from the clipboard's mark, the places with icons of their own, the tag index, the archive place
//! rules, the platform's folder reader, path comparison, trash and video decoding, the program's one audio player ([`PLAYER`]), and the icon cache, which is the views' [`ItemIcons`].

use crate::app_state::discovery::Discovery;
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::app_state::view_prefs::ViewPrefsStore;
use crate::commands::Cmd;
use crate::icons::{Icon, Icons, ItemAt, LocalItem};
use crate::network::NetworkMonitor;
use crate::ops::clip::CutMark;
use filemar_core::folder_colors::Rgb;
use filemar_core::navigation::{RecentFiles, RecentPlaces};
use filemar_core::tags::ItemTags;
use filemar_core::view_sections::ViewSections;
use filemar_fs::control::Control;
use filemar_fs::listing::{Attrs, DirReader, Ext, FileType, ItemKind, Listing};
use filemar_fs::path::{LocalPath, PathCase, Place};
use filemar_fs::transfer::TrashRoom;
use filemar_platform::{Location, PlaceIcon};
use filemar_view::columns::ColumnRegistry;
use filemar_view::view_cmd::WindowCmd;
use filemar_view::view_host::{CutMarks, IconGeneration, ItemIcons, PlacesIn, ThumbStamp, Thumbnail, ViewHost};
use filemar_view::view_prefs::ViewPrefs;
use gpui::{App, BorrowAppContext as _, EntityId, Window};
use std::io;
use std::sync::{Arc, LazyLock};

/// The one host every list hands its views.
pub(crate) static HOST: AppViewHost = AppViewHost;

pub(crate) struct AppViewHost;

/// The program's one audio player, made with the first view that asks for it: every window's views play through
/// it, so two windows never sound at once.
static PLAYER: LazyLock<filemar_audio::player::Player> = LazyLock::new(filemar_audio::player::Player::new);

impl ViewHost for AppViewHost {
    fn prefs<'a>(&self, cx: &'a App) -> &'a ViewPrefs {
        ViewPrefsStore::read(cx)
    }

    fn view_sections<'a>(&self, cx: &'a App) -> &'a ViewSections {
        &SettingsStore::read(cx).views
    }

    fn change_views(&self, cx: &mut App, f: &mut dyn FnMut(&mut ViewSections) -> bool) -> bool {
        SettingsStore::change_if(cx, |s| f(&mut s.views))
    }

    fn recent_folders<'a>(&self, cx: &'a App) -> &'a RecentPlaces {
        &SessionStore::read(cx).recent_folders
    }

    fn recent_files<'a>(&self, cx: &'a App) -> &'a RecentFiles {
        &SessionStore::read(cx).recent_files
    }

    fn locations<'a>(&self, cx: &'a App) -> &'a [Location] {
        Discovery::get(cx).locations().get().map_or(&[], Vec::as_slice)
    }

    fn shortcut_label(&self, cmd: WindowCmd, cx: &App) -> Option<String> {
        let cmd = match cmd {
            WindowCmd::Undo => Cmd::Undo,
        };
        crate::commands::keymap::shortcut_label(cmd, cx)
    }

    fn cut_marks<'a>(&self, cx: &'a App) -> Option<CutMarks<'a>> {
        let mark = CutMark::get(cx)?;
        let items = mark.items.as_ref()?;
        Some(CutMarks { folder: &items.folder, names: &items.names, version: mark.version.get() })
    }

    fn places_in(&self, folder: &LocalPath, cx: &App) -> PlacesIn {
        let shared = Discovery::get(cx).places_for(&NetworkMonitor::get(cx).snapshot());
        PlacesIn::new(
            shared.places.subfolders(folder).into_iter().map(|(name, icon)| (name.to_owned(), icon)).collect(),
        )
    }

    fn tags_under(&self, folder: LocalPath) -> Vec<(LocalPath, ItemTags)> {
        crate::tag_index::items_under(folder)
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        filemar_platform::current().dir_reader()
    }

    fn list_folder(&self, folder: &Place, control: &Control) -> io::Result<Listing> {
        Ok(crate::list::list_folder(folder, control)?)
    }

    fn opens_as(&self, item: &Place, kind: ItemKind) -> Option<Place> {
        crate::archive::opens_as(item.clone(), kind)
    }

    fn path_case(&self) -> PathCase {
        filemar_platform::current().path_case()
    }

    fn trash_room(&self, path: &LocalPath) -> TrashRoom {
        filemar_platform::current().trash_bin().trash_room(path)
    }

    fn videos(&self) -> &'static dyn filemar_view::view_host::Videos {
        filemar_platform::current().videos()
    }

    fn audio(&self) -> &'static dyn filemar_view::view_host::Audio {
        &*PLAYER
    }

    fn icons(&self, cx: &mut App, f: &mut dyn FnMut(&mut (dyn ItemIcons + 'static), &mut App)) {
        cx.update_global::<Icons, _>(|icons, cx| f(icons, cx));
    }

    fn columns(&self) -> &'static ColumnRegistry {
        super::columns::registry()
    }
}

impl ItemIcons for Icons {
    fn new_folder(&mut self, old: Option<IconGeneration>) -> IconGeneration {
        Icons::new_folder(self, old)
    }

    fn release(&mut self, generation: IconGeneration) {
        Icons::release(self, generation);
    }

    fn take_missed(&mut self) -> bool {
        Icons::take_missed(self)
    }

    fn wait(&mut self, list: EntityId) {
        Icons::wait(self, list);
    }

    fn drop_evicted(&mut self, window: &mut Window, cx: &App) {
        Icons::drop_evicted(self, window, cx);
    }

    fn type_icon(&mut self, ty: &FileType, px: u32) -> Option<Icon> {
        Icons::type_icon(self, ty, px)
    }

    fn needs_item_icon(&self, ext: Option<&Ext>, kind: ItemKind, attrs: Attrs) -> bool {
        filemar_platform::current().icons().needs_item_icon(ext, kind, attrs)
    }

    fn item_icon(&mut self, item: LocalItem, px: u32, generation: IconGeneration) -> Option<Icon> {
        Icons::item_icon(self, item, px, generation)
    }

    fn thumbnail(&mut self, item: LocalItem, stamp: ThumbStamp, px: u32, generation: IconGeneration) -> Thumbnail {
        Icons::thumbnail(self, item, stamp, px, generation)
    }

    fn coming_since(&self) -> Option<f64> {
        Icons::coming_since(self)
    }

    fn shows_thumbnails_at(&mut self, px: u32, generation: IconGeneration) {
        Icons::shows_thumbnails_at(self, px, generation);
    }

    fn folder_icon(&mut self, color: Rgb, px: u32) -> Option<Icon> {
        Icons::folder_icon(self, color, px)
    }

    fn place_icon(&mut self, place: PlaceIcon, at: ItemAt, px: u32) -> Option<Icon> {
        Icons::place_icon(self, place, at, px)
    }

    fn type_name(&mut self, ty: &FileType) -> Option<&str> {
        Icons::type_name(self, ty)
    }
}
