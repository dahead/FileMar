//! The app's side of the views' port ([`ViewHost`]): the settings, the session and the locations from their stores,
//! shortcut labels from the keymap, the cut items from the clipboard's mark, the tag index, the archive place
//! rules and the icon cache, which is the views' [`ItemIcons`].

use crate::app_state::discovery::Discovery;
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::icons::{Icon, Icons, ItemAt, LocalItem};
use crate::ops::clip::CutMark;
use filemar_core::folder_colors::Rgb;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::view_sections::ViewSections;
use filemar_fs::listing::{Attrs, Ext, FileType, ItemKind};
use filemar_fs::path::{LocalPath, PlaceKind};
use filemar_platform::{Location, PlaceIcon};
use filemar_view::view_cmd::ViewCmd;
use filemar_view::view_host::{CutMarks, IconGeneration, ItemIcons, ThumbStamp, ViewHost};
use gpui::{App, BorrowAppContext as _, EntityId, Window};
use std::path::{Path, PathBuf};

/// The one host every list hands its views.
pub(crate) static HOST: AppViewHost = AppViewHost;

pub(crate) struct AppViewHost;

impl ViewHost for AppViewHost {
    fn settings<'a>(&self, cx: &'a App) -> &'a Settings {
        SettingsStore::read(cx)
    }

    fn settings_version(&self, cx: &App) -> u64 {
        SettingsStore::version(cx)
    }

    fn change_views(&self, cx: &mut App, f: &mut dyn FnMut(&mut ViewSections) -> bool) -> bool {
        SettingsStore::change_if(cx, |s| f(&mut s.views))
    }

    fn session<'a>(&self, cx: &'a App) -> &'a Session {
        SessionStore::read(cx)
    }

    fn locations<'a>(&self, cx: &'a App) -> &'a [Location] {
        Discovery::get(cx).locations().get().map_or(&[], Vec::as_slice)
    }

    fn shortcut_label(&self, cmd: ViewCmd, cx: &App) -> Option<String> {
        crate::commands::keymap::shortcut_label(Cmd::of_view(cmd), cx)
    }

    fn cut_marks<'a>(&self, cx: &'a App) -> Option<CutMarks<'a>> {
        CutMark::get(cx).map(|c| CutMarks { folder: &c.folder, names: &c.names, version: c.version })
    }

    fn tags_under(&self, folder: PathBuf) -> Vec<(PathBuf, String)> {
        crate::tag_index::items_under(folder)
    }

    fn is_archive_name(&self, name: &str) -> bool {
        crate::archive::is_archive_name(name)
    }

    fn place_kind(&self, path: &Path) -> PlaceKind {
        crate::archive::kind_of(path)
    }

    fn local_path(&self, path: &Path) -> Option<LocalPath> {
        crate::archive::local_path(path)
    }

    fn icons(&self, cx: &mut App, f: &mut dyn FnMut(&mut (dyn ItemIcons + 'static), &mut App)) {
        cx.update_global::<Icons, _>(|icons, cx| f(icons, cx));
    }
}

impl ItemIcons for Icons {
    fn new_folder(&mut self, old: Option<IconGeneration>) -> IconGeneration {
        Icons::new_folder(self, old)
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

    fn thumbnail(&mut self, item: LocalItem, stamp: ThumbStamp, px: u32, generation: IconGeneration) -> Option<Icon> {
        Icons::thumbnail(self, item, stamp, px, generation)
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
