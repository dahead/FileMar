//! Renaming and deleting in the navigation pane. Rename (F2 while the pane has the keyboard, or the row's menu) turns
//! the row's name into a text field: Enter or clicking elsewhere renames, Esc cancels, and a name that cannot be
//! used is explained under the field (Enter keeps it open then). What a rename changes depends on the row: a folder
//! or file is renamed on disk (undoable; its favorite, folder color, tags and the tabs showing it follow), a tag
//! takes the new name in every file carrying it, a saved search is renamed (undoable). Delete (Del) does what the
//! row's menu's Delete does; both keys never reach the list's selection while the pane has the keyboard.

use super::Root;
use crate::commands::key::KeyboardShortcut;
use crate::commands::{Cmd, keymap};
use crate::shared::Shared;
use crate::sidebar::{Row, Section};
use crate::theme::{Palette, metrics as m};
use crate::widgets::{self, InputEvent, TextInput};
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::saved_search::{self, SavedSearch};
use filemar_core::undo::UndoEntry;
use filemar_core::{tags, virtual_folder};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, deferred, div,
    px,
};
use std::path::{Path, PathBuf};

/// What a rename in the pane changes.
#[derive(Clone)]
enum Target {
    /// A folder or file on disk.
    Item(PathBuf),
    /// A tag (its name).
    Tag(String),
    /// A saved search (its id).
    Search(String),
}

/// A row being renamed in place.
pub struct SideRename {
    /// The row: its section and path.
    section: Section,
    path: PathBuf,
    target: Target,
    original: String,
    input: Entity<TextInput>,
    /// Why the typed name cannot be used (translated).
    problem: Option<&'static str>,
    /// The field had the keyboard (losing it afterwards renames).
    focused: bool,
    _sub: Subscription,
}

/// Whether `row`'s item is a folder or file the pane may rename, delete and cut: not drives, network locations,
/// the user folders or cloud roots (their subfolders are), like in Explorer.
pub(super) fn side_item_movable(row: &Row) -> bool {
    if virtual_folder::is_virtual(&row.path) || row.dim {
        return false;
    }
    let fixed = matches!(row.section, Section::Drives | Section::QuickAccess | Section::Cloud);
    row.file || (row.path.parent().is_some() && (row.sub || (row.network.is_none() && !fixed)))
}

impl Root {
    /// What renaming `row` would change and its current name; `None` for rows that cannot be renamed.
    fn side_rename_target(&self, row: &Row, cx: &gpui::App) -> Option<(Target, String)> {
        if row.saved_search {
            let search = saved_search::by_name(&Shared::get(cx).settings.saved_searches, &row.name)?;
            return Some((Target::Search(search.id.clone()), search.name.clone()));
        }
        if row.tag.is_some() {
            return Some((Target::Tag(row.name.to_string()), row.name.to_string()));
        }
        let local = !filemar_core::remote::is_remote(&row.path) && !crate::archive::in_archive(&row.path);
        let name = row.path.file_name()?.to_string_lossy().into_owned();
        (local && side_item_movable(row)).then(|| (Target::Item(row.path.clone()), name))
    }

    /// Whether `row` can be renamed in place.
    pub(super) fn side_can_rename(&self, row: &Row, cx: &gpui::App) -> bool {
        self.side_rename_target(row, cx).is_some()
    }

    /// `row` is being renamed.
    pub(super) fn side_renaming(&self, row: &Row) -> bool {
        self.chrome.side_rename.as_ref().is_some_and(|r| r.section == row.section && r.path == row.path)
    }

    /// Turns `row`'s name into a text field (F2, the row's menu).
    pub(super) fn start_side_rename(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) {
        let Some((target, original)) = self.side_rename_target(row, cx) else { return };
        // A file's name is selected without its extension, like in the list; tags and searches have none.
        let no_extension = !matches!(target, Target::Item(_)) || !row.file;
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_name(original.clone(), no_extension, cx);
            input
        });
        let sub = cx.subscribe_in(&input, window, |root, _, e: &InputEvent, window, cx| match e {
            InputEvent::Submit => root.finish_side_rename(true, window, cx),
            InputEvent::Cancel => root.finish_side_rename(false, window, cx),
            // Switching to another window keeps the field open; clicking elsewhere in this one renames.
            InputEvent::Blur => {
                if root.chrome.side_rename.as_ref().is_some_and(|r| r.focused) && window.is_window_active() {
                    root.side_rename_left(cx);
                }
            }
            InputEvent::Changed => root.check_side_rename(cx),
            InputEvent::Key(_) => {}
        });
        // Focused once the field is part of the drawn frame.
        let focus = input.read(cx).focus_handle(cx);
        let weak = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            window.focus(&focus, cx);
            let _ = weak.update(cx, |root, _| {
                if let Some(r) = &mut root.chrome.side_rename {
                    r.focused = true;
                }
            });
        });
        self.chrome.side_rename = Some(SideRename {
            section: row.section,
            path: row.path.clone(),
            target,
            original,
            input,
            problem: None,
            focused: false,
            _sub: sub,
        });
        cx.notify();
    }

    fn check_side_rename(&mut self, cx: &mut Context<Self>) {
        let Some(r) = &self.chrome.side_rename else { return };
        let text = r.input.read(cx).text();
        let shared = Shared::get(cx);
        let problem = match &r.target {
            Target::Item(_) => {
                let rules = shared.platform.name_rules();
                rules.problem(rules.clean(text)).map(|p| p.message())
            }
            Target::Tag(old) => {
                let name = text.trim();
                let taken = name != old && shared.settings.tags.iter().flatten().any(|d| d.name == name);
                let id = tags::invalid_name(name).or(taken.then_some(filemar_core::tr_mark!("tags.name_taken")));
                id.map(t)
            }
            Target::Search(id) => {
                let list = &shared.settings.saved_searches;
                let taken = saved_search::name_taken(list, text, id);
                taken.then(|| t("saved_search.name_taken"))
            }
        };
        if let Some(r) = &mut self.chrome.side_rename {
            r.problem = problem;
        }
        cx.notify();
    }

    /// Enter (`commit`) renames unless the name cannot be used (the field stays open then), Esc cancels; the pane
    /// gets the keyboard back.
    fn finish_side_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        if commit && self.chrome.side_rename.as_ref().is_some_and(|r| r.problem.is_some()) {
            return;
        }
        let Some(r) = self.chrome.side_rename.take() else { return };
        if commit {
            let text = r.input.read(cx).text().to_owned();
            self.apply_side_rename(r.target, &r.original, &text, cx);
        }
        window.focus(&self.chrome.sidebar_focus, cx);
        cx.notify();
    }

    /// The field lost the keyboard to a click elsewhere: a usable name is taken, any other is dropped.
    fn side_rename_left(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.chrome.side_rename.take() else { return };
        if r.problem.is_none() {
            let text = r.input.read(cx).text().to_owned();
            self.apply_side_rename(r.target, &r.original, &text, cx);
        }
        cx.notify();
    }

    fn apply_side_rename(&mut self, target: Target, original: &str, text: &str, cx: &mut Context<Self>) {
        let name = text.trim();
        if name.is_empty() || name == original {
            return;
        }
        match target {
            Target::Search(id) => {
                let found = saved_search::by_id(&Shared::get(cx).settings.saved_searches, &id).cloned();
                if let Some(search) = found {
                    self.store_saved_search(SavedSearch { name: name.to_owned(), ..search }, true, cx);
                }
            }
            Target::Tag(old) => {
                let defs = &Shared::get(cx).settings.tags;
                let color = defs.iter().flatten().find(|d| d.name == old).map_or_else(tags::gray, |d| d.color);
                self.tag_edited(Some(&old), name, color, cx);
            }
            Target::Item(path) => self.rename_side_item(&path, original, text, cx),
        }
    }

    /// Renames the folder or file at `path` from `original` to `text` on a worker; done, it goes on the undo stack.
    fn rename_side_item(&mut self, path: &Path, original: &str, text: &str, cx: &mut Context<Self>) {
        let platform = Shared::get(cx).platform;
        let rules = platform.name_rules();
        let new = rules.clean(text).to_owned();
        let Some(folder) = path.parent().map(Path::to_path_buf) else { return };
        if new == original || rules.problem(&new).is_some() {
            return;
        }
        let case_only = platform.path_case().eq(&new, original);
        let (tx, rx) = futures::channel::oneshot::channel();
        let (at, old, to) = (folder.clone(), original.to_owned(), new.clone());
        let spawned = std::thread::Builder::new().name("rename".into()).spawn(move || {
            let _ = tx.send(filemar_core::rename::rename_one(&at, &old, &to, case_only));
        });
        if spawned.is_err() {
            return;
        }
        let old = original.to_owned();
        cx.spawn(async move |root, cx| {
            let Ok(result) = rx.await else { return };
            let _ = root.update(cx, |root, cx| match result {
                Ok(()) => {
                    let entry = UndoEntry::Rename { folder: folder.clone(), pairs: vec![(old.into(), new.into())] };
                    root.record_undo(entry, cx);
                    root.refresh_folders(&[folder], cx);
                    cx.refresh_windows();
                }
                Err(e) => root.show_message(e, true, cx),
            });
        })
        .detach();
    }

    /// Delete for `row`: a saved search goes (undoable), a tag asks first, a folder or file goes to the trash.
    pub(super) fn delete_side_row(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) {
        if row.saved_search {
            self.delete_saved_search(&row.name, cx);
        } else if row.tag.is_some() {
            self.ask_delete_tag(&row.name, window, cx);
        } else if side_item_movable(row) {
            let id = self.id.clone();
            crate::ops::start(OpKind::Trash, vec![row.path.clone()], None, &id, cx);
        }
    }

    /// Commands on items while the pane has the keyboard (`Cmd::acts_on_items`): Rename and Delete (the keymap's
    /// keys, F2 and Del by default) act on the highlighted row, the others do nothing – none of them ever reaches
    /// the list's selection. While a row is renamed, the field keeps its text keys, Rename selects the next part
    /// of the name and every other such command does nothing. True when the key was one of them.
    pub(super) fn side_command_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(shortcut) = KeyboardShortcut::from_keystroke(&e.keystroke) else { return false };
        let renaming = self.chrome.side_rename.is_some();
        // Text keys go on to the field's input handler (stopping them here would swallow the character).
        if renaming && super::keyboard::field_key(shortcut, e.prefer_character_input) {
            return false;
        }
        let Some(command) = keymap::command_for(shortcut) else { return false };
        if !command.id.acts_on_items() {
            return false;
        }
        if let Some(r) = self.chrome.side_rename.as_ref().filter(|_| command.id == Cmd::Rename) {
            r.input.update(cx, |input, cx| input.next_name_part(cx));
            return true;
        }
        if renaming || !matches!(command.id, Cmd::Rename | Cmd::Delete) {
            return true;
        }
        if let Some(row) = self.chrome.sidebar.focused_row().cloned() {
            match command.id {
                Cmd::Rename => self.start_side_rename(&row, window, cx),
                _ => self.delete_side_row(&row, window, cx),
            }
        }
        true
    }

    /// The name of `row`, or the text field while it is renamed (with the reason under it when the name cannot be
    /// used).
    pub(super) fn side_row_label(
        &self,
        row: &Row,
        zoom: f32,
        p: &'static Palette,
        window: &Window,
        cx: &gpui::App,
    ) -> AnyElement {
        let editing = self.chrome.side_rename.as_ref().filter(|_| self.side_renaming(row));
        let Some(r) = editing else {
            return div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(if row.dim { p.text_tertiary } else { p.text })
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
                .child(problem);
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
