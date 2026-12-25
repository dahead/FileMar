//! How the list looks (core `folder_view`): view, sort order, grouping and the views' sections (the classic views'
//! zoom, columns and widths, the timeline's unit) belong to the list (its tab) and stay while it browses from folder to folder. Only a folder whose
//! look the user saved shows that look when it is opened (walking through the landscape stays in it); a change made
//! here changes the list until it is saved for the folder. A list with a preset of its own (the compare result)
//! keeps the list's look aside and takes it back when it leaves the preset.

use super::{FileList, ListEvent};
use crate::app::views::registry;
use crate::app_state::settings_store::SettingsStore;
use crate::list::view_states::ViewStates;
use filemar_core::folder_view::{CLASSIC, ClassicLook, Look};
use filemar_core::settings::SortOrder;
use filemar_core::settings::{ColumnId, ModeId};
use filemar_core::view_sections::ViewSections;
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_i18n::tf;
use filemar_ui_base::notice::{self, Notice};
use filemar_view::columns::{Needs, order};
use filemar_view::registry::DeepUse;
use gpui::{App, Context};
use std::sync::Arc;

/// The parts of the look the list keeps beside its view, sort order and grouping.
#[derive(Default)]
pub(super) struct LookState {
    /// The views' sections, kept without being read here (each view reads its own; the classic views' through
    /// [`FileList::classic_look`] until they are a view crate).
    pub(crate) views: ViewSections,
    /// The saved look of the shown folder as last read, and the settings version it was read at.
    saved: Option<Look>,
    seen_version: u64,
    mode: LookMode,
}

/// Whose look the list shows.
#[derive(Default)]
enum LookMode {
    /// Its own, or the shown folder's saved one.
    #[default]
    Own,
    /// A preset (the compare result): the settings are neither read nor written, and the list's own look waits
    /// `aside` until it leaves the preset.
    Preset { aside: Look },
}

/// What following the settings changed of the shown folder's look ([`LookState::follow`]).
pub(super) enum LookChange {
    /// Nothing: a preset is shown, the settings were already seen, or the saved look is the same.
    None,
    /// Only the saved look (forgotten, or the one shown anyway).
    SavedOnly,
    /// The saved look, which the list has to show.
    Show(Look),
}

impl LookState {
    /// The parts of `look` the list keeps here (a new list, before it shows a folder).
    pub(super) fn new(look: Look) -> LookState {
        LookState { views: look.views, ..Default::default() }
    }

    /// A preset is shown: nothing of the look is read from or written to the settings.
    pub(super) fn is_preset(&self) -> bool {
        matches!(self.mode, LookMode::Preset { .. })
    }

    /// Whether the shown folder has a saved look and whether it is `current`, the look the list shows.
    pub(super) fn folder_state(&self, current: &Look) -> FolderViewState {
        match &self.saved {
            _ if self.is_preset() => FolderViewState::Unavailable,
            None => FolderViewState::Unsaved,
            Some(look) if look == current => FolderViewState::Saved,
            Some(_) => FolderViewState::Changed,
        }
    }

    /// Follows the settings at `version`, in which the shown folder has the saved look `saved`; `current` is the
    /// look the list shows.
    pub(super) fn follow(&mut self, version: u64, saved: Option<&Look>, current: &Look) -> LookChange {
        if self.is_preset() || self.seen_version == version {
            return LookChange::None;
        }
        self.seen_version = version;
        if saved == self.saved.as_ref() {
            return LookChange::None;
        }
        self.saved = saved.cloned();
        match saved.filter(|&look| look != current) {
            Some(look) => LookChange::Show(look.clone()),
            None => LookChange::SavedOnly,
        }
    }
}

/// Whether the shown folder has a saved look, and whether the list still shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FolderViewState {
    /// A preset of its own (the compare result): nothing can be saved.
    Unavailable,
    Unsaved,
    Saved,
    /// Saved, but the list shows another look now.
    Changed,
}

impl FileList {
    /// The classic views' section of the look (zoom, columns, widths).
    pub(super) fn classic_look(&self) -> Arc<ClassicLook> {
        CLASSIC.get(&self.look.views)
    }

    /// The look the list shows now.
    pub(crate) fn current_look(&self) -> Look {
        Look {
            view: self.core.mode(),
            sort: self.core.shown().sort(),
            group_by: self.grouping.by(),
            views: self.look.views.clone(),
        }
    }

    /// The list's own look (a preset of its own aside), as its tab keeps it.
    pub(crate) fn own_look(&self) -> Look {
        match &self.look.mode {
            LookMode::Preset { aside } => aside.clone(),
            LookMode::Own => self.current_look(),
        }
    }

    /// Takes `look` as it is but its view, which it returns for the caller to switch to; the caller sorts and
    /// builds the view.
    fn take_look(&mut self, look: Look) -> ModeId {
        self.core.set_sort(look.sort);
        self.grouping.set_by(look.group_by);
        self.look.views = look.views;
        look.view
    }

    /// The look the tab had when it was saved (a restored tab, before it shows a folder).
    pub(in crate::list) fn set_tab_look(&mut self, views: &mut ViewStates, look: Look, cx: &mut Context<Self>) {
        let view = self.take_look(look);
        // Before the first folder: entering does not start any work yet.
        self.switch_mode(views, view, true, cx);
    }

    /// Takes the shown folder's saved look, if it has one (on navigation); else the list keeps its own, only the
    /// sections that belong to a folder go (the timeline's unit: another folder spans another time). The items are sorted and the view built by
    /// the caller. A view walked through (the landscape) stays shown.
    pub(super) fn load_look(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        // A compare view has its own look, never stored; leaving it takes the list's own look back.
        if self.in_compare_view() {
            if !self.look.is_preset() {
                self.look.mode = LookMode::Preset { aside: self.current_look() };
            }
            let view = self.take_look(super::annotations::preset());
            self.switch_mode(views, view, true, cx);
            self.look.saved = None;
            return;
        }
        let mut view = self.core.mode();
        if let LookMode::Preset { aside } = std::mem::take(&mut self.look.mode) {
            view = self.take_look(aside);
        }
        let settings = SettingsStore::read(cx);
        self.look.seen_version = SettingsStore::version(cx);
        self.look.saved =
            settings.list.saved_look(self.core.folder(), filemar_platform::current().path_case()).cloned();
        match self.look.saved.clone() {
            Some(look) => {
                let saved = self.take_look(look);
                // A view walked through stays itself.
                if !registry().stays_on_browse(view) {
                    view = saved;
                }
            }
            None => {
                for spec in registry().specs().iter().filter(|s| s.folder_look) {
                    self.look.views.remove(spec.id);
                }
            }
        }
        self.switch_mode(views, view, true, cx);
    }

    /// Follows the settings after a change (here, in another list, in the settings window): a look saved for the
    /// shown folder elsewhere is taken; a forgotten one leaves the list as it is.
    pub(super) fn sync_look(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        let (settings, version) = (SettingsStore::read(cx), SettingsStore::version(cx));
        let saved = settings.list.saved_look(self.core.folder(), filemar_platform::current().path_case());
        let before = self.current_look();
        let look = match self.look.follow(version, saved, &before) {
            LookChange::None => return,
            LookChange::SavedOnly => None,
            LookChange::Show(look) => Some(look),
        };
        if let Some(look) = look {
            // Not entered: a view switched by a change elsewhere keeps its scan, room or level (entering the metro
            // map would scan it again, the first-person view would build its room anew).
            self.apply_look_changes(views, &before, look, false, cx);
            cx.emit(ListEvent::LookChanged);
        }
        cx.notify();
    }

    /// Applies what differs between `before` and `look`; a new view is entered when `enter`.
    fn apply_look_changes(
        &mut self,
        views: &mut ViewStates,
        before: &Look,
        look: Look,
        enter: bool,
        cx: &mut Context<Self>,
    ) {
        if look.view != before.view && look.view != self.core.mode() {
            let marked = self.filter_marked();
            self.switch_mode(views, look.view, enter, cx);
            // A view that marks the filter's matches keeps every item; the others leave items out.
            if marked != self.filter_marked() && self.is_filtered() {
                self.rebuild_view();
            }
            if let Some(item) = self.core.sel().cursor() {
                self.core.viewport_mut().scroll_mut().to_item = Some(item);
            }
        }
        if CLASSIC.get(&look.views).zoom != CLASSIC.get(&before.views).zoom
            && let Some(item) = self.core.sel().cursor()
        {
            self.core.viewport_mut().scroll_mut().to_item = Some(item);
        }
        if look.group_by != before.group_by && look.group_by != self.grouping.by() {
            self.grouping.set_by(look.group_by);
            self.rebuild_view();
        }
        if look.sort != before.sort {
            self.set_sort(look.sort, cx);
        }
        if look.views != before.views {
            self.look.views = look.views;
        }
        cx.notify();
    }

    /// Changes the list's look with `change` (the folder's saved look stays until it is saved again). A new view
    /// without a zoom of its own takes that view's default zoom.
    pub(super) fn edit_look(&mut self, views: &mut ViewStates, cx: &mut Context<Self>, change: impl FnOnce(&mut Look)) {
        let before = self.current_look();
        let mut look = before.clone();
        change(&mut look);
        if look.view != before.view
            && CLASSIC.get(&look.views).zoom == CLASSIC.get(&before.views).zoom
            && let Some(zoom) = SettingsStore::read(cx).list.icon_size(look.view)
        {
            CLASSIC.change(&mut look.views, |c| c.zoom = zoom);
        }
        if look == before {
            return;
        }
        // Only `set_mode` changes the view here.
        self.apply_look_changes(views, &before, look, true, cx);
        if !self.look.is_preset() {
            cx.emit(ListEvent::LookChanged);
        }
    }

    /// [`Self::edit_look`] of the classic views' section (zoom, columns, widths).
    pub(super) fn edit_classic_look(
        &mut self,
        views: &mut ViewStates,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ClassicLook),
    ) {
        self.edit_look(views, cx, |l| _ = CLASSIC.change(&mut l.views, change));
    }

    /// Whether the shown folder has a saved look and whether the list shows it.
    pub(crate) fn folder_view_state(&self) -> FolderViewState {
        self.look.folder_state(&self.current_look())
    }

    /// Saves the list's look for the shown folder: from now on the folder opens with it.
    pub(crate) fn save_folder_view(&mut self, cx: &mut Context<Self>) {
        if self.look.is_preset() {
            return;
        }
        let (folder, case, look) =
            (self.core.folder().to_path_buf(), filemar_platform::current().path_case(), self.current_look());
        self.look.saved = Some(look.clone());
        SettingsStore::change(cx, |s| {
            s.list.save_look(&folder, case, look);
        });
        cx.notify();
    }

    /// Forgets the shown folder's saved look: it shows the look of the tab browsing into it again.
    pub(crate) fn forget_folder_view(&mut self, cx: &mut Context<Self>) {
        if self.look.is_preset() {
            return;
        }
        let (folder, case) = (self.core.folder().to_path_buf(), filemar_platform::current().path_case());
        self.look.saved = None;
        SettingsStore::change_if(cx, |s| s.list.forget_look(&folder, case));
        cx.notify();
    }

    /// Switches the view.
    pub(in crate::list) fn set_mode(&mut self, views: &mut ViewStates, mode: ModeId, cx: &mut Context<Self>) {
        if self.core.mode() == mode {
            return;
        }
        self.edit_look(views, cx, |l| l.view = mode);
        self.core.new_view();
        if let Some(item) = self.core.sel().cursor() {
            self.core.viewport_mut().scroll_mut().to_item = Some(item);
        }
        // The items selected below the folder stay in the views that keep or make them only.
        if registry().deep_use(mode) == DeepUse::Drops {
            self.deep_clear();
        }
        cx.notify();
    }

    /// The sort order the user chose (header click, sort command); sorting by compare marks belongs to this
    /// comparison.
    pub(in crate::list) fn sort_by_user(&mut self, views: &mut ViewStates, sort: SortOrder, cx: &mut Context<Self>) {
        if order::column(crate::app::columns::registry(), sort.key).needs.any(Needs::COMPARE_MARKS) {
            return self.set_sort(sort, cx);
        }
        self.edit_look(views, cx, |l| l.sort = sort);
        // The list may have had this order while it sorted by compare marks.
        self.set_sort(sort, cx);
    }

    /// A zoom step of the current view (larger or smaller icons and rows), or back to the icon size the settings
    /// give the view. In the landscape the camera moves forward or back instead, or flies to the overview; the
    /// timeline scales its lane and cards, the metro map zooms around its middle.
    ///
    /// A view with a zoom level tells its new one in the status bar: the command bar's button that shows it may be
    /// hidden.
    pub(in crate::list) fn zoom(&mut self, views: &mut ViewStates, change: ZoomChange, cx: &mut Context<Self>) {
        let before = self.zoom_level(views, cx);
        self.change_zoom(views, change, cx);
        if let Some(level) = self.zoom_level(views, cx).filter(|&level| Some(level) != before) {
            notice::post(Notice::info(tf!("list.zoom_level", tf!("format.percent", level.percent()))));
        }
    }

    /// The zoom level of the current view: its size against the size it starts with; `None` in a view that zooms
    /// smoothly, moves a camera or does not zoom.
    pub(in crate::list) fn zoom_level(&self, views: &ViewStates, cx: &App) -> Option<ZoomLevel> {
        if self.read_view(views, |v, vcx| v.can_zoom(vcx, ZoomChange::Reset)).is_some() {
            return self.read_view(views, |v, vcx| v.zoom_level(vcx));
        }
        let mode = self.core.mode();
        let standard = mode.classic()?.clamp_zoom(SettingsStore::read(cx).list.icon_size(mode)?);
        Some(ZoomLevel::of(self.classic_look().zoom as f32, standard as f32))
    }

    fn change_zoom(&mut self, views: &mut ViewStates, change: ZoomChange, cx: &mut Context<Self>) {
        if self.with_view(views, cx, |v, vcx, cx| v.zoom(vcx, change, cx)) {
            return;
        }
        let mode = self.core.mode();
        let Some(size) = self.classic_zoom(change, cx) else { return };
        self.edit_look(views, cx, |l| {
            l.view = mode;
            CLASSIC.change(&mut l.views, |c| c.zoom = size);
        });
    }

    /// Whether [`FileList::zoom`] by `change` changes anything: not at the end of the range, not at the standard
    /// size already, not in views without zoom (treemap, sunburst, first person, platformer, calendar, library).
    pub(in crate::list) fn can_zoom(&self, views: &ViewStates, change: ZoomChange, cx: &App) -> bool {
        if let Some(can) = self.read_view(views, |v, vcx| v.can_zoom(vcx, change)) {
            return can;
        }
        self.classic_zoom(change, cx).is_some()
    }

    /// The icon size of the shown classic view after `change`; `None` where nothing changes or another view is
    /// shown.
    fn classic_zoom(&self, change: ZoomChange, cx: &App) -> Option<u32> {
        let mode = self.core.mode();
        let standard = SettingsStore::read(cx).list.icon_size(mode)?;
        mode.classic()?.zoom_change(self.classic_look().zoom, standard, change)
    }

    /// The icon size of the current view.
    pub(super) fn icon_size(&self) -> f32 {
        self.classic_look().zoom as f32
    }

    /// "Group by" of the shown folder.
    pub(crate) fn group_by(&self) -> filemar_fs::listing::GroupBy {
        self.grouping.by()
    }

    /// Groups the details view by `by`.
    pub(in crate::list) fn set_group_by(
        &mut self,
        views: &mut ViewStates,
        by: filemar_fs::listing::GroupBy,
        cx: &mut Context<Self>,
    ) {
        self.edit_look(views, cx, |l| l.group_by = by);
    }

    /// Shows or hides column `c` of the details view (Name stays).
    pub(in crate::list) fn toggle_column(&mut self, views: &mut ViewStates, c: ColumnId, cx: &mut Context<Self>) {
        if c == ColumnId::NAME {
            return;
        }
        self.edit_classic_look(views, cx, |l| {
            let shown = l.columns.contains(&c);
            l.columns.set_shown(c, !shown);
        });
    }

    /// Whether the user gave any column a width of its own (else every column has its auto width).
    pub(crate) fn has_column_widths(&self) -> bool {
        !self.classic_look().widths.is_empty()
    }

    /// Every column gets its auto width again (Size all columns to fit).
    pub(in crate::list) fn size_columns_to_fit(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.edit_classic_look(views, cx, |c| c.widths.clear());
    }
}
