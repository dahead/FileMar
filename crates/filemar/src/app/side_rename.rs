//! Renaming and deleting in the navigation pane. Rename (F2 while the pane has the keyboard, or the row's menu) turns
//! the row's name into a text field: Enter or clicking elsewhere renames, Esc cancels, and a name that cannot be
//! used is explained under the field (Enter keeps it open then). What a rename changes depends on the row: a folder
//! or file is renamed on disk (undoable; its favorite, folder color, tags and the tabs showing it follow), a tag
//! takes the new name in every file carrying it, a saved search is renamed (undoable). Delete (Del) does what the
//! row's menu's Delete does; both keys never reach the list's selection while the pane has the keyboard.

use super::file_ops;
use super::nav_pane;
use super::nav_pane::NavPane;
use super::part::{WinCx, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::sidebar::{Row, RowTarget, Section};
use crate::widgets::{self, InputEvent, TextInput};
use filemar_core::tags::TagNameProblem;
use filemar_core::undo::UndoEntry;
use filemar_fs::path::{FileName, ItemPath, LocalPath, NameProblem, NameShape, Place};
use filemar_fs::rename::Rename;
use filemar_fs::search::{self, SavedSearch, SavedSearchId};
use filemar_fs::tags::TagId;
use filemar_i18n::t;
use filemar_ui_base::notice::Notice;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, AppContext as _, Entity, Focusable as _, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, deferred, div, px,
};
use std::ffi::OsString;
use std::path::Path;

/// What a rename in the pane changes.
#[derive(Clone)]
enum Target {
    /// A folder or file on disk.
    Item(LocalPath),
    /// A tag.
    Tag(TagId),
    /// A saved search (its id).
    Search(SavedSearchId),
}

/// Why the name typed into a row cannot be used.
#[derive(Clone, Copy)]
enum RenameProblem {
    /// Not a name for a file or folder on this system.
    Name(NameProblem),
    Tag(TagNameProblem),
    /// Another saved search has the name.
    SearchTaken,
}

impl RenameProblem {
    /// The problem in the UI language.
    fn message(self) -> &'static str {
        match self {
            RenameProblem::Name(problem) => problem.message(),
            RenameProblem::Tag(problem) => problem.message(),
            RenameProblem::SearchTaken => t("saved_search.name_taken"),
        }
    }
}

/// A row being renamed in place.
pub(super) struct SideRename {
    /// The row: its section and what it leads to.
    section: Section,
    row: RowTarget,
    target: Target,
    original: String,
    input: Entity<TextInput>,
    /// Why the typed name cannot be used.
    problem: Option<RenameProblem>,
    /// The field had the keyboard (losing it afterwards renames).
    focused: bool,
    _sub: Subscription,
}

/// Whether `row`'s item is a folder or file the pane may rename, delete and cut: not drives, network locations,
/// the user folders or cloud roots (their subfolders are), like in Explorer.
pub(super) fn side_item_movable(row: &Row) -> bool {
    if row.is_virtual() || row.state.dim {
        return false;
    }
    let fixed = matches!(row.section, Section::Drives | Section::QuickAccess | Section::Cloud);
    // A root (`/`, a drive, a share, a server's root) is never moved.
    let root = match &row.target {
        RowTarget::Place(Place::Folder(path)) => path.parent().is_none(),
        RowTarget::Place(Place::Remote(at)) => at.is_root(),
        RowTarget::Place(_) | RowTarget::Action(_) => false,
        RowTarget::File(_) => return true,
    };
    !root && (row.sub || (row.state.network.is_none() && !fixed))
}

/// What renaming `row` would change and its current name; `None` for rows that cannot be renamed.
fn rename_target(row: &Row, cx: &App) -> Option<(Target, String)> {
    if let Some(id) = row.saved_search() {
        let search = search::saved_by_id(&SettingsStore::read(cx).search.saved_searches, id)?;
        return Some((Target::Search(search.id), search.name.clone()));
    }
    if let Some(tag) = row.tag() {
        return Some((Target::Tag(tag.clone()), tag.to_string()));
    }
    // Only a folder or file on this computer is renamed from here.
    let path = match &row.target {
        RowTarget::Place(Place::Folder(path)) | RowTarget::File(ItemPath::Local(path)) => path,
        RowTarget::Place(_) | RowTarget::File(ItemPath::Remote(_)) | RowTarget::Action(_) => return None,
    };
    let name = path.file_name()?.to_string_lossy().into_owned();
    side_item_movable(row).then(|| (Target::Item(path.clone()), name))
}

/// Whether `row` can be renamed in place.
pub(super) fn can_rename(row: &Row, cx: &App) -> bool {
    rename_target(row, cx).is_some()
}

impl NavPane {
    /// Rename while a row is renamed: the field selects the next part of the name. False while none is.
    pub(super) fn next_name_part(&self, cx: &mut App) -> bool {
        let Some(r) = &self.side_rename else { return false };
        r.input.update(cx, |input, cx| input.next_name_part(cx));
        true
    }

    /// A row is being renamed.
    pub(super) fn is_renaming(&self) -> bool {
        self.side_rename.is_some()
    }

    /// `row` is being renamed.
    pub(super) fn renaming(&self, row: &Row) -> bool {
        self.side_rename.as_ref().is_some_and(|r| r.section == row.section && r.row == row.target)
    }

    /// Rename on `row`: the next part of the name while it is renamed, else its name turns into a text field.
    pub(super) fn rename_row(&mut self, row: &Row, wcx: &mut WinCx<'_, '_>) {
        if !self.next_name_part(wcx.cx) {
            self.start_rename(row, wcx);
        }
    }

    /// Turns `row`'s name into a text field (F2, the row's menu).
    pub(super) fn start_rename(&mut self, row: &Row, wcx: &mut WinCx<'_, '_>) {
        let Some((target, original)) = rename_target(row, wcx.cx) else { return };
        // A file's name is selected without its extension, like in the list; tags and searches have none.
        let shape = if matches!(target, Target::Item(_)) && row.is_file() { NameShape::File } else { NameShape::Whole };
        let window = &mut *wcx.window;
        let input = wcx.cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_name(original.clone(), shape, cx);
            input
        });
        let sub = wcx.cx.subscribe_in(&input, wcx.window, |root, _, e: &InputEvent, window, cx| {
            root.with_part(nav_pane::at, window, cx, |pane, wcx| match e {
                InputEvent::Submit => pane.finish_rename(true, wcx),
                InputEvent::Cancel => pane.finish_rename(false, wcx),
                // Switching to another window keeps the field open; clicking elsewhere in this one renames.
                InputEvent::Blur => {
                    if pane.side_rename.as_ref().is_some_and(|r| r.focused) && wcx.window.is_window_active() {
                        pane.rename_left(wcx);
                    }
                }
                InputEvent::Changed => pane.check_rename(wcx),
                InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => {}
            });
        });
        // Focused once the field is part of the drawn frame.
        let focus = input.read(wcx.cx).focus_handle(wcx.cx);
        let weak = wcx.cx.weak_entity();
        wcx.window.on_next_frame(move |window, cx| {
            window.focus(&focus, cx);
            let _ = weak.update(cx, |root, cx| {
                root.with_part(nav_pane::at, window, cx, |pane, _| {
                    if let Some(r) = &mut pane.side_rename {
                        r.focused = true;
                    }
                })
            });
        });
        self.side_rename = Some(SideRename {
            section: row.section,
            row: row.target.clone(),
            target,
            original,
            input,
            problem: None,
            focused: false,
            _sub: sub,
        });
        wcx.request(WindowRequest::Notify);
    }

    fn check_rename(&mut self, wcx: &mut WinCx<'_, '_>) {
        let Some(r) = &self.side_rename else { return };
        let text = r.input.read(wcx.cx).text();
        let settings = SettingsStore::read(wcx.cx);
        let problem = match &r.target {
            Target::Item(_) => {
                let rules = filemar_platform::current().name_rules();
                rules.problem(rules.clean(text)).map(RenameProblem::Name)
            }
            Target::Tag(old) => {
                let list = settings.list.tags.clone().unwrap_or_default();
                list.check_name(Some(old), text).err().map(RenameProblem::Tag)
            }
            Target::Search(id) => {
                let list = &settings.search.saved_searches;
                search::saved_name_taken(list, text, *id).then_some(RenameProblem::SearchTaken)
            }
        };
        if let Some(r) = &mut self.side_rename {
            r.problem = problem;
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Enter (`commit`) renames unless the name cannot be used (the field stays open then), Esc cancels; the pane
    /// gets the keyboard back.
    fn finish_rename(&mut self, commit: bool, wcx: &mut WinCx<'_, '_>) {
        if commit && self.side_rename.as_ref().is_some_and(|r| r.problem.is_some()) {
            return;
        }
        let Some(r) = self.side_rename.take() else { return };
        if commit {
            let text = r.input.read(wcx.cx).text().to_owned();
            apply_rename(r.target, &r.original, &text, wcx);
        }
        wcx.window.focus(self.sidebar_focus(), wcx.cx);
        wcx.request(WindowRequest::Notify);
    }

    /// The field lost the keyboard to a click elsewhere: a usable name is taken, any other is dropped.
    fn rename_left(&mut self, wcx: &mut WinCx<'_, '_>) {
        let Some(r) = self.side_rename.take() else { return };
        if r.problem.is_none() {
            let text = r.input.read(wcx.cx).text().to_owned();
            apply_rename(r.target, &r.original, &text, wcx);
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Delete for a tag's or saved search's `row`: a saved search goes (undoable), a tag asks first. A folder or
    /// file goes like the list's items (`delete_selected`).
    pub(super) fn delete_row(&mut self, row: &Row, wcx: &mut WinCx<'_, '_>) {
        if let Some(id) = row.saved_search() {
            super::saved_searches::delete_search(id, wcx);
        } else if let Some(tag) = row.tag() {
            super::tagging::ask_delete_tag(tag, wcx);
        }
    }

    /// The name of `row`, or the text field while it is renamed (with the reason under it when the name cannot be
    /// used).
    pub(super) fn row_label(&self, row: &Row, zoom: f32, p: &'static Palette, window: &Window, cx: &App) -> AnyElement {
        let editing = self.side_rename.as_ref().filter(|_| self.renaming(row));
        let Some(r) = editing else {
            return div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(if row.state.dim { p.text_tertiary } else { p.text })
                .child(row.name.clone())
                .into_any_element();
        };
        let height = (m::SIDEBAR_ROW_HEIGHT - 4.0) * zoom;
        let field = widgets::text_field(&r.input, p, window, cx).flex_1().min_w_0().h(px(height)).px(px(4.0));
        let problem = r.problem.map(|problem| {
            let tip = div()
                .absolute()
                .left_0()
                .top(px(height + 2.0))
                .px(px(6.0))
                .py(px(3.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .bg(p.popup)
                .border_1()
                .border_color(p.divider)
                .text_size(px(m::FONT_SMALL))
                .text_color(crate::list::ERROR)
                .child(problem.message());
            // Over the rows below.
            deferred(tip).with_priority(1)
        });
        div()
            .id("side_rename")
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            // Clicks into the field place the caret; they neither open the row nor start a drag.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(field)
            .children(problem)
            .into_any_element()
    }
}

/// Applies a rename typed into a row: a saved search or a tag takes the new name, a folder or file is renamed on disk.
fn apply_rename(target: Target, original: &str, text: &str, wcx: &mut WinCx<'_, '_>) {
    let name = text.trim();
    if name.is_empty() || name == original {
        return;
    }
    match target {
        Target::Search(id) => {
            let found = search::saved_by_id(&SettingsStore::read(wcx.cx).search.saved_searches, id).cloned();
            if let Some(search) = found {
                super::saved_searches::store_search(
                    SavedSearch { name: name.to_owned(), ..search },
                    crate::dialogs::DialogMode::Edit,
                    wcx,
                );
            }
        }
        Target::Tag(old) => {
            let list = SettingsStore::read(wcx.cx).list.tags.clone().unwrap_or_default();
            if let Ok(name) = list.check_name(Some(&old), name) {
                super::tagging::tag_edited(Some(&old), &name, list.color_of(&old), wcx);
            }
        }
        Target::Item(path) => rename_item(&path, original, text, wcx),
    }
}

/// Renames the folder or file at `path` from `original` to `text` on a worker; done, it goes on the undo stack.
fn rename_item(path: &Path, original: &str, text: &str, wcx: &mut WinCx<'_, '_>) {
    let platform = filemar_platform::current();
    let rules = platform.name_rules();
    let new = rules.clean(text).to_owned();
    let Some(folder) = path.parent().map(Path::to_path_buf) else { return };
    if new == original || rules.problem(&new).is_some() {
        return;
    }
    let Some(to) = FileName::new(&new) else { return };
    let case_only = platform.path_case().eq(&new, original);
    let (at, from, old) = (folder.clone(), path.to_path_buf(), OsString::from(original));
    // The navigation pane renames only items on this computer.
    let work = move || crate::ops::rename::rename_item(&at, &from, &old, &to, case_only, false);
    let old = original.to_owned();
    filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "rename", work, |root, result, window, cx| match result {
        None => {}
        Some(Ok(())) => {
            if let Some(local) = crate::archive::local_path(&folder) {
                let entry =
                    UndoEntry::Rename { folder: local, renames: vec![Rename { old: old.into(), new: new.into() }] };
                root.with_part(file_ops::at, window, cx, |t, wcx| t.record_undo(entry, wcx));
            }
            root.with_part(file_ops::at, window, cx, |t, wcx| t.refresh_folders(&[folder], wcx));
            cx.refresh_windows();
        }
        Some(Err(e)) => root.ask(WindowRequest::Message(Notice::failure(e)), window, cx),
    });
}
