//! The pane as the door to the list for the window: every call that may change the folder, the items or the mode
//! (navigate, go up, file changes, search, mode, look) and every question only a view answers (zoom, view commands,
//! item targets of picks, context anchor, status, the classic header's columns) goes through here – the changes as
//! the pane's methods, the questions through [`ShownList`]. Calls that touch only the model (selection, compare
//! marks, find text) stay on the list ([`ListPane::list`]).

use super::ListPane;
use crate::list::show::StatusText;
use crate::list::view_states::ViewStates;
use crate::list::{FileList, Scope};
use crate::widgets::menu::MenuEntry;
use filemar_core::copy_path::PathFormat;
use filemar_core::folder_view::Look;
use filemar_core::settings::{Column, ModeId};
use filemar_core::zoom::ZoomStep;
use filemar_fs::listing::{GroupBy, SortOrder};
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_view::item_targets::{ItemOp, Targets};
use filemar_view::rows;
use filemar_view::view_cmd::ViewCmd;
use gpui::{App, Context, Entity, Pixels, Point};
use std::ffi::OsString;
use std::ops::Deref;
use std::path::PathBuf;

/// Forwards a call that may change the list to it.
macro_rules! forward {
    ($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
        pub(crate) fn $name(&mut self, $($arg: $ty,)* cx: &mut Context<Self>) $(-> $ret)? {
            self.with_list(cx, |l, views, cx| l.$name(views, $($arg,)* cx))
        }
    };
}

/// Forwards a question to the list.
macro_rules! ask {
    ($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub(crate) fn $name(&self, $($arg: $ty),*) -> $ret {
            self.list.$name(self.views, $($arg),*)
        }
    };
}

/// The list as the pane shows it, for reading: the model (through `Deref`) and the questions only a view answers.
pub(crate) struct ShownList<'a> {
    list: &'a FileList,
    views: &'a ViewStates,
}

impl Deref for ShownList<'_> {
    type Target = FileList;

    fn deref(&self) -> &FileList {
        self.list
    }
}

impl ShownList<'_> {
    ask!(targets() -> Targets);
    ask!(has_targets() -> bool);
    ask!(has_view_targets() -> bool);
    ask!(target_paths_as(format: PathFormat) -> String);
    ask!(selected_folder_paths() -> Vec<PathBuf>);
    ask!(can_open_location() -> bool);
    ask!(can_zoom(step: ZoomStep) -> bool);
    ask!(context_anchor() -> Option<Point<Pixels>>);
    ask!(holds_pointer() -> bool);
    ask!(status_text() -> StatusText);
    ask!(chrome_stamp() -> u64);
    ask!(view_checked(cmd: ViewCmd) -> Option<bool>);
    ask!(view_command_state(cmd: ViewCmd) -> Option<bool>);
    ask!(view_filter_matches() -> Option<usize>);

    /// Opens the system's terminal in the selected folder, or in the shown one.
    pub(crate) fn open_terminal(&self) {
        self.list.open_terminal(self.views);
    }
}

impl ListPane {
    /// The list as shown, for reading.
    pub(crate) fn shown<'a>(&'a self, cx: &'a App) -> ShownList<'a> {
        ShownList { list: self.list.read(cx), views: &self.views }
    }

    forward!(navigate(place: Place));
    forward!(show_folder(place: Place));
    forward!(show_from_outside(folder: Place, select: Option<OsString>));
    forward!(go_up());
    forward!(files_changed(folders: &[PathBuf]));
    forward!(open_selected());
    forward!(open_selected_confirmed());
    forward!(open_selected_in_new_tabs());
    forward!(open_file_location());
    forward!(set_mode(mode: ModeId));
    forward!(set_tab_look(look: Look));
    forward!(set_group_by(by: GroupBy));
    forward!(sort_by_user(sort: SortOrder));
    forward!(size_columns_to_fit());
    forward!(zoom(step: ZoomStep));
    forward!(view_command(cmd: ViewCmd) -> bool);
    forward!(run_view_op(op: ItemOp, targets: &Targets) -> bool);
    forward!(focus_find(scope: Scope));
    forward!(set_find_scope(scope: Scope));

    /// The search box's text changed (`FileList::set_find_text`); a search starts after the pause it asks for.
    pub(crate) fn set_find_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(pause) = self.with_list(cx, |l, views, cx| l.set_find_text(views, text, cx)) else { return };
        let timer = cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(pause).await;
            let _ = pane.update(cx, |p: &mut ListPane, cx| p.with_list(cx, |l, views, cx| l.poll_find(views, cx)));
        });
        self.list.update(cx, |l, _| l.wait_for_search(timer));
    }
    forward!(set_find_recursive(recursive: bool));
    forward!(submit_find());
    forward!(clear_find());
    forward!(search_here(scope: Scope, recursive: bool, query: &str));
    forward!(toggle_column(c: Column));

    /// A shortcut to each target in the shown folder (`FileList::create_shortcuts`).
    pub(crate) fn create_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.with_list(cx, |l, views, _| l.create_shortcuts(views));
    }

    /// Entries of the column menu (right click on the header) of `pane`'s list: every column with a check mark, the
    /// file's own columns first, then media, then the cloud sync state, separated by kind; Name stays.
    pub(crate) fn column_menu_entries(pane: &Entity<ListPane>, cx: &App) -> Vec<MenuEntry> {
        let classic = pane.read(cx).list.read(cx).classic_look();
        let columns = &classic.columns;
        let mut entries = Vec::with_capacity(Column::ALL.len() + 2);
        for (i, &c) in Column::ALL.iter().enumerate() {
            if i > 0 && Column::ALL[i - 1].group() != c.group() {
                entries.push(MenuEntry::Separator);
            }
            let text = match c {
                Column::Status => t("list.status_cloud_folders"),
                _ => rows::label(c),
            };
            let pane = pane.downgrade();
            entries.push(
                MenuEntry::item(text, move |_, cx| {
                    _ = pane.update(cx, |p, cx| p.toggle_column(c, cx));
                })
                .checked(columns.contains(&c))
                .enabled(c != Column::Name),
            );
        }
        entries
    }
}
