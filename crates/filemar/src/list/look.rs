//! How the shown folder looks (core `folder_view`): view, zoom, sort order, grouping and the details view's columns
//! with their widths come from the folder's remembered entry over the defaults, and a change the user makes here
//! goes back there (or into the defaults while remembering is off), so every list showing the folder follows. A
//! list with a preset of its own (the compare result) never reads or writes the settings.

use super::FileList;
use crate::shared::Shared;
use filemar_core::folder_view::Look;
use filemar_core::listing::sort::{SortKey, SortOrder};
use filemar_core::settings::{Column, ViewMode};
use gpui::{BorrowAppContext as _, Context};
use std::collections::BTreeMap;

/// The parts of the look the list keeps beside its view, sort order and grouping.
#[derive(Default)]
pub(super) struct LookState {
    pub zoom: u32,
    pub columns: Vec<Column>,
    pub widths: BTreeMap<String, f32>,
    /// The timeline's unit (`None`: the fitting one).
    pub timeline_unit: Option<filemar_core::timeline::TimeUnit>,
    /// The look last taken from the settings and the settings version it was taken at: a change in the settings
    /// applies only the parts that changed, so what the list keeps for itself (sorting by compare marks, walking
    /// through the landscape) stays.
    resolved: Option<(Look, u64)>,
    /// A preset of its own: the settings are neither read nor written.
    pub fixed: bool,
}

impl LookState {
    /// The parts of `look` the list keeps here (a new list, before it shows a folder).
    pub fn new(look: Look) -> LookState {
        LookState { zoom: look.zoom, columns: look.columns, widths: look.widths, ..Default::default() }
    }
}

impl FileList {
    /// The look the list shows now.
    pub(super) fn current_look(&self) -> Look {
        Look {
            view: self.mode,
            zoom: self.look.zoom,
            sort: self.sort,
            group_by: self.group_by,
            columns: self.look.columns.clone(),
            widths: self.look.widths.clone(),
            timeline_unit: self.look.timeline_unit,
        }
    }

    /// Takes the shown folder's look from the settings (on navigation); the items are sorted and the view built by
    /// the caller. Walking through the landscape stays in it.
    pub(super) fn load_look(&mut self, cx: &Context<Self>) {
        // A compare view has its own look, never stored; leaving it takes the folders' looks again.
        self.look.fixed = self.in_compare_view();
        if self.look.fixed {
            let look = super::compare_view::preset();
            (self.mode, self.sort, self.group_by) = (look.view, look.sort, look.group_by);
            (self.look.zoom, self.look.columns, self.look.widths) = (look.zoom, look.columns, look.widths);
            self.look.timeline_unit = look.timeline_unit;
            self.look.resolved = None;
            return;
        }
        let shared = Shared::get(cx);
        let look = shared.settings.look_for(&self.folder, self.platform.path_case());
        if self.mode != ViewMode::Landscape {
            self.mode = look.view;
        }
        self.sort = look.sort;
        self.group_by = look.group_by;
        self.look.zoom = look.zoom;
        self.look.columns.clone_from(&look.columns);
        self.look.widths.clone_from(&look.widths);
        self.look.timeline_unit = look.timeline_unit;
        self.look.resolved = Some((look, shared.settings_version));
    }

    /// Follows the settings after a change (here, in another list, in the settings window): the parts of the
    /// folder's look that changed there.
    pub(super) fn sync_look(&mut self, cx: &mut Context<Self>) {
        let shared = Shared::get(cx);
        if self.look.fixed || self.look.resolved.as_ref().is_some_and(|r| r.1 == shared.settings_version) {
            return;
        }
        let look = shared.settings.look_for(&self.folder, self.platform.path_case());
        let version = shared.settings_version;
        let Some((before, _)) = self.look.resolved.replace((look.clone(), version)) else { return };
        self.apply_look_changes(&before, look, cx);
    }

    /// Applies what differs between `before` and `look`.
    fn apply_look_changes(&mut self, before: &Look, look: Look, cx: &mut Context<Self>) {
        if look.view != before.view && look.view != self.mode {
            self.mode = look.view;
            if let Some(item) = self.sel.cursor {
                self.scroll.to_item = Some(item);
            }
        }
        if look.zoom != before.zoom {
            self.look.zoom = look.zoom;
            if let Some(item) = self.sel.cursor {
                self.scroll.to_item = Some(item);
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

    /// Changes the shown folder's look with `change`: remembered for the folder (or the defaults), so every list
    /// showing it follows; a preset of its own changes this list only.
    pub(super) fn edit_look(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Look)) {
        if self.look.fixed {
            let before = self.current_look();
            let mut look = before.clone();
            change(&mut look);
            return self.apply_look_changes(&before, look, cx);
        }
        let (folder, case) = (self.folder.clone(), self.platform.path_case());
        let changed = cx.update_global::<Shared, _>(|s, _| {
            let changed = s.settings.edit_look(&folder, case, change).is_some();
            if changed {
                s.save_settings();
            }
            changed
        });
        if changed {
            self.sync_look(cx);
        }
    }

    /// Switches the view (remembered for the folder).
    pub fn set_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        // Walking out of the landscape into the view the folder already has: nothing to remember.
        let stored = self.look.resolved.as_ref().map(|r| r.0.view);
        self.edit_look(cx, |l| l.view = mode);
        if self.mode != mode && stored == Some(mode) {
            self.mode = mode;
        }
        if let Some(item) = self.sel.cursor {
            self.scroll.to_item = Some(item);
        }
        if mode == ViewMode::Timeline {
            self.timeline_entered();
        }
        cx.notify();
    }

    /// The sort order the user chose (header click, sort command): remembered for the folder, except sorting by
    /// compare marks, which belongs to this comparison.
    pub fn sort_by_user(&mut self, sort: SortOrder, cx: &mut Context<Self>) {
        if sort.key == SortKey::Compare {
            return self.set_sort(sort, cx);
        }
        self.edit_look(cx, |l| l.sort = sort);
        // The folder may have had this order stored while the list sorted by compare marks.
        self.set_sort(sort, cx);
    }

    /// One zoom step of the current view (`true` = larger icons and rows), remembered for the folder. In the
    /// landscape the camera moves forward or back instead; the timeline scales its lane and cards.
    pub fn zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        if self.is_landscape() {
            return self.scape_zoom(larger, cx);
        }
        if self.is_timeline() {
            return self.timeline_zoom(larger, cx);
        }
        let mode = self.mode;
        let Some(size) = filemar_core::zoom::step(mode, self.look.zoom, larger) else { return };
        self.edit_look(cx, |l| {
            l.view = mode;
            l.zoom = size;
        });
    }

    /// The icon size of the current view.
    pub(super) fn icon_size(&self) -> f32 {
        self.look.zoom as f32
    }

    /// "Group by" of the shown folder.
    pub fn group_by(&self) -> filemar_core::listing::group::GroupBy {
        self.group_by
    }

    /// Groups the details view by `by` (remembered for the folder).
    pub fn set_group_by(&mut self, by: filemar_core::listing::group::GroupBy, cx: &mut Context<Self>) {
        self.edit_look(cx, |l| l.group_by = by);
    }

    /// Shows or hides column `c` of the details view (remembered for the folder; Name stays).
    pub fn toggle_column(&mut self, c: Column, cx: &mut Context<Self>) {
        if c == Column::Name {
            return;
        }
        self.edit_look(cx, |l| match l.columns.iter().position(|&x| x == c) {
            Some(i) => _ = l.columns.remove(i),
            None => l.columns.push(c),
        });
    }

    /// Whether the user gave any column a width of its own (else every column has its auto width).
    pub fn has_column_widths(&self) -> bool {
        !self.look.widths.is_empty()
    }

    /// Every column gets its auto width again (Size all columns to fit).
    pub fn size_columns_to_fit(&mut self, cx: &mut Context<Self>) {
        self.edit_look(cx, |l| l.widths.clear());
    }
}
