//! How the list looks (core `folder_view`): view, zoom, sort order, grouping and the details view's columns with
//! their widths belong to the list (its tab) and stay while it browses from folder to folder. Only a folder whose
//! look the user saved shows that look when it is opened (walking through the landscape stays in it); a change made
//! here changes the list until it is saved for the folder. A list with a preset of its own (the compare result)
//! keeps the list's look aside and takes it back when it leaves the preset.

use super::{FileList, ListEvent};
use crate::shared::Shared;
use filemar_core::folder_view::Look;
use filemar_core::settings::{Column, ViewMode};
use filemar_fs::listing::{SortKey, SortOrder};
use gpui::{BorrowAppContext as _, Context};
use std::collections::BTreeMap;

/// The parts of the look the list keeps beside its view, sort order and grouping.
#[derive(Default)]
pub(super) struct LookState {
    pub(crate) zoom: u32,
    pub(crate) columns: Vec<Column>,
    pub(crate) widths: BTreeMap<String, f32>,
    /// The timeline's unit (`None`: the fitting one).
    pub(crate) timeline_unit: Option<filemar_scenes::timeline::TimeUnit>,
    /// The saved look of the shown folder as last read, and the settings version it was read at.
    saved: Option<Look>,
    seen_version: u64,
    /// A preset of its own: the settings are neither read nor written.
    pub(crate) fixed: bool,
    /// The list's own look while a preset is shown.
    aside: Option<Look>,
}

impl LookState {
    /// The parts of `look` the list keeps here (a new list, before it shows a folder).
    pub(super) fn new(look: Look) -> LookState {
        LookState { zoom: look.zoom, columns: look.columns, widths: look.widths, ..Default::default() }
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
    /// The look the list shows now.
    pub(crate) fn current_look(&self) -> Look {
        Look {
            view: self.core.mode(),
            zoom: self.look.zoom,
            sort: self.core.sort,
            group_by: self.group_by,
            columns: self.look.columns.clone(),
            widths: self.look.widths.clone(),
            timeline_unit: self.look.timeline_unit,
        }
    }

    /// The list's own look (a preset of its own aside), as its tab keeps it.
    pub(crate) fn own_look(&self) -> Look {
        self.look.aside.clone().filter(|_| self.look.fixed).unwrap_or_else(|| self.current_look())
    }

    /// Whether `look` is the one shown now (without copying the current one).
    fn shows(&self, look: &Look) -> bool {
        look.view == self.core.mode()
            && look.zoom == self.look.zoom
            && look.sort == self.core.sort
            && look.group_by == self.group_by
            && look.columns == self.look.columns
            && look.widths == self.look.widths
            && look.timeline_unit == self.look.timeline_unit
    }

    /// Takes `look` as it is but its view, which it returns for the caller to switch to; the caller sorts and
    /// builds the view.
    fn take_look(&mut self, look: Look) -> ViewMode {
        (self.core.sort, self.group_by) = (look.sort, look.group_by);
        (self.look.zoom, self.look.columns, self.look.widths) = (look.zoom, look.columns, look.widths);
        self.look.timeline_unit = look.timeline_unit;
        look.view
    }

    /// The look the tab had when it was saved (a restored tab, before it shows a folder).
    pub(crate) fn set_tab_look(&mut self, look: Look, cx: &mut Context<Self>) {
        let view = self.take_look(look);
        // Before the first folder: entering does not start any work yet.
        self.switch_mode(view, true, cx);
    }

    /// Takes the shown folder's saved look, if it has one (on navigation); else the list keeps its own, only the
    /// timeline's unit goes, since another folder spans another time. The items are sorted and the view built by
    /// the caller. Walking through the landscape stays in it.
    pub(super) fn load_look(&mut self, cx: &mut Context<Self>) {
        // A compare view has its own look, never stored; leaving it takes the list's own look back.
        self.look.fixed = self.in_compare_view();
        if self.look.fixed {
            if self.look.aside.is_none() {
                self.look.aside = Some(self.current_look());
            }
            let view = self.take_look(super::compare_view::preset());
            self.switch_mode(view, true, cx);
            self.look.saved = None;
            return;
        }
        let mut view = self.core.mode();
        if let Some(own) = self.look.aside.take() {
            view = self.take_look(own);
        }
        let shared = Shared::get(cx);
        self.look.seen_version = shared.settings_version;
        self.look.saved =
            shared.settings.saved_look(self.core.folder(), filemar_platform::current().path_case()).cloned();
        match self.look.saved.clone() {
            Some(look) => {
                let saved = self.take_look(look);
                // A 3D view stays itself.
                if !matches!(view, ViewMode::Landscape | ViewMode::Fsn) {
                    view = saved;
                }
            }
            None => self.look.timeline_unit = None,
        }
        self.switch_mode(view, true, cx);
    }

    /// Follows the settings after a change (here, in another list, in the settings window): a look saved for the
    /// shown folder elsewhere is taken; a forgotten one leaves the list as it is.
    pub(super) fn sync_look(&mut self, cx: &mut Context<Self>) {
        let shared = Shared::get(cx);
        if self.look.fixed || self.look.seen_version == shared.settings_version {
            return;
        }
        self.look.seen_version = shared.settings_version;
        let saved = shared.settings.saved_look(self.core.folder(), filemar_platform::current().path_case());
        if saved == self.look.saved.as_ref() {
            return;
        }
        self.look.saved = saved.cloned();
        if let Some(look) = self.look.saved.clone().filter(|l| !self.shows(l)) {
            let before = self.current_look();
            // Not entered: a view switched by a change elsewhere keeps its scan, room or level (entering the metro
            // map would scan it again, the first-person view would build its room anew).
            self.apply_look_changes(&before, look, false, cx);
            cx.emit(ListEvent::LookChanged);
        }
        cx.notify();
    }

    /// Applies what differs between `before` and `look`; a new view is entered when `enter`.
    fn apply_look_changes(&mut self, before: &Look, look: Look, enter: bool, cx: &mut Context<Self>) {
        if look.view != before.view && look.view != self.core.mode() {
            let fsn = self.is_fsn();
            self.switch_mode(look.view, enter, cx);
            // The FSN view filters by fading, the others by leaving items out.
            if fsn != self.is_fsn() && self.is_filtered() {
                self.rebuild_view();
            }
            if let Some(item) = self.core.sel.cursor {
                self.core.scroll.to_item = Some(item);
            }
        }
        if look.zoom != before.zoom {
            self.look.zoom = look.zoom;
            if let Some(item) = self.core.sel.cursor {
                self.core.scroll.to_item = Some(item);
            }
        }
        if look.group_by != before.group_by && look.group_by != self.group_by {
            self.group_by = look.group_by;
            self.rebuild_view();
        }
        if look.sort != before.sort {
            self.set_sort(look.sort, cx);
        }
        if look.columns != before.columns {
            self.look.columns = look.columns;
        }
        if look.widths != before.widths {
            self.look.widths = look.widths;
        }
        if look.timeline_unit != before.timeline_unit {
            self.look.timeline_unit = look.timeline_unit;
        }
        cx.notify();
    }

    /// Changes the list's look with `change` (the folder's saved look stays until it is saved again). A new view
    /// without a zoom of its own takes that view's default zoom.
    pub(super) fn edit_look(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Look)) {
        let before = self.current_look();
        let mut look = before.clone();
        change(&mut look);
        if look.view != before.view && look.zoom == before.zoom {
            look.zoom = Shared::get(cx).settings.icon_size(look.view);
        }
        if look == before {
            return;
        }
        // Only `set_mode` changes the view here.
        self.apply_look_changes(&before, look, true, cx);
        if !self.look.fixed {
            cx.emit(ListEvent::LookChanged);
        }
    }

    /// Whether the shown folder has a saved look and whether the list shows it.
    pub(crate) fn folder_view_state(&self) -> FolderViewState {
        match &self.look.saved {
            _ if self.look.fixed => FolderViewState::Unavailable,
            None => FolderViewState::Unsaved,
            Some(look) if self.shows(look) => FolderViewState::Saved,
            Some(_) => FolderViewState::Changed,
        }
    }

    /// Saves the list's look for the shown folder: from now on the folder opens with it.
    pub(crate) fn save_folder_view(&mut self, cx: &mut Context<Self>) {
        if self.look.fixed {
            return;
        }
        let (folder, case, look) =
            (self.core.folder().to_path_buf(), filemar_platform::current().path_case(), self.current_look());
        self.look.saved = Some(look.clone());
        cx.update_global::<Shared, _>(|s, cx| {
            s.settings.save_look(&folder, case, look);
            s.save_settings(cx);
        });
        cx.notify();
    }

    /// Forgets the shown folder's saved look: it shows the look of the tab browsing into it again.
    pub(crate) fn forget_folder_view(&mut self, cx: &mut Context<Self>) {
        if self.look.fixed {
            return;
        }
        let (folder, case) = (self.core.folder().to_path_buf(), filemar_platform::current().path_case());
        self.look.saved = None;
        cx.update_global::<Shared, _>(|s, cx| {
            if s.settings.forget_look(&folder, case) {
                s.save_settings(cx);
            }
        });
        cx.notify();
    }

    /// Switches the view.
    pub(crate) fn set_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        if self.core.mode() == mode {
            return;
        }
        self.edit_look(cx, |l| l.view = mode);
        if let Some(item) = self.core.sel.cursor {
            self.core.scroll.to_item = Some(item);
        }
        // The books selected below the folder stay in the classic views and the library only.
        let classic = matches!(
            mode,
            ViewMode::Details | ViewMode::List | ViewMode::Tiles | ViewMode::MediumIcons | ViewMode::LargeIcons
        );
        if !classic && mode != ViewMode::Library {
            self.deep_clear();
        }
        cx.notify();
    }

    /// The sort order the user chose (header click, sort command); sorting by compare marks belongs to this
    /// comparison.
    pub(crate) fn sort_by_user(&mut self, sort: SortOrder, cx: &mut Context<Self>) {
        if sort.key == SortKey::Compare {
            return self.set_sort(sort, cx);
        }
        self.edit_look(cx, |l| l.sort = sort);
        // The list may have had this order while it sorted by compare marks.
        self.set_sort(sort, cx);
    }

    /// One zoom step of the current view (`true` = larger icons and rows). In the landscape the camera moves
    /// forward or back instead; the timeline scales its lane and cards, the metro map zooms around its middle.
    pub(crate) fn zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        if self.with_view(cx, |v, vcx, cx| v.zoom(vcx, larger, cx)) {
            return;
        }
        let mode = self.core.mode();
        let Some(size) = filemar_core::zoom::step(mode, self.look.zoom, larger) else { return };
        self.edit_look(cx, |l| {
            l.view = mode;
            l.zoom = size;
        });
    }

    /// Whether [`FileList::zoom`] in that direction changes anything: not at the end of the range, not in views
    /// without zoom (treemap, sunburst, first person, platformer, calendar, library).
    pub(crate) fn can_zoom(&self, larger: bool) -> bool {
        if let Some(can) = self.read_view(|v, vcx| v.can_zoom(vcx, larger)) {
            return can;
        }
        filemar_core::zoom::step(self.core.mode(), self.look.zoom, larger).is_some()
    }

    /// The icon size of the current view.
    pub(super) fn icon_size(&self) -> f32 {
        self.look.zoom as f32
    }

    /// "Group by" of the shown folder.
    pub(crate) fn group_by(&self) -> filemar_fs::listing::GroupBy {
        self.group_by
    }

    /// Groups the details view by `by`.
    pub(crate) fn set_group_by(&mut self, by: filemar_fs::listing::GroupBy, cx: &mut Context<Self>) {
        self.edit_look(cx, |l| l.group_by = by);
    }

    /// Shows or hides column `c` of the details view (Name stays).
    pub(crate) fn toggle_column(&mut self, c: Column, cx: &mut Context<Self>) {
        if c == Column::Name {
            return;
        }
        self.edit_look(cx, |l| match l.columns.iter().position(|&x| x == c) {
            Some(i) => _ = l.columns.remove(i),
            None => l.columns.push(c),
        });
    }

    /// Whether the user gave any column a width of its own (else every column has its auto width).
    pub(crate) fn has_column_widths(&self) -> bool {
        !self.look.widths.is_empty()
    }

    /// Every column gets its auto width again (Size all columns to fit).
    pub(crate) fn size_columns_to_fit(&mut self, cx: &mut Context<Self>) {
        self.edit_look(cx, |l| l.widths.clear());
    }
}
