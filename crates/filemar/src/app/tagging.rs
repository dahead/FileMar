//! Tagging the selection, functions over the window's context (the item actions part owns the commands): "Tags ▸" in
//! the context menu and the Edit menu (every tag with its color, checked when all selected items carry it, a dash when
//! some do, then "New tag…"), "Tags ▸" in the menu of a navigation pane row (a tag toggled on its item), Ctrl+Alt+1…9 for the first nine tags and the palette's tag entries; new, edited and
//! deleted tags. Tags are written on a worker whose result comes back through the item actions part; the step can be
//! undone, and the tag index and the lists showing the items follow.

use super::Root;
use super::dialog::{Ask, Kind};
use super::file_ops;
use super::item_actions;
use super::item_actions::ItemActions;
use super::part::{WinCx, WinRead, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command, TagSlot};
use crate::dialogs::confirm::{Confirm, Proceed};
use crate::list::TagCheck;
use crate::prefs::TagHost;
use crate::tag_index::TagIndexService;
use filemar_core::folder_colors::Rgb;
use filemar_core::tags::{TagChange, TagDef, TagWriteResult};
use filemar_core::undo::UndoEntry;
use filemar_fs::path::LocalPath;
use filemar_fs::tags::{TagId, TagName};
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::keys::AsKeystroke;
use filemar_ui_base::notice::Notice;
use gpui::{App, AppContext as _, Entity, WeakEntity, Window};
use gpui_popup_menu::{MenuEntry, MenuItem, Submenu};
use std::path::PathBuf;

/// "Tags ▸" for the selection of the active list.
pub(super) fn tags_menu(read: WinRead<'_>, entity: &Entity<Root>, cx: &App) -> MenuEntry {
    let list = SettingsStore::read(cx).list.tags.clone().unwrap_or_default();
    let (writable, selection) = read
        .active_list()
        .map(|l| {
            let l = l.read(cx);
            (l.tags_writable(), Some(l.selection_tags()))
        })
        .unwrap_or_default();
    let selection = selection.unwrap_or_default();
    let mut entries = Vec::with_capacity(list.len() + 2);
    for (pos, def) in list.iter().enumerate() {
        let (entity, tag) = (entity.clone(), def.id());
        let mut entry = MenuItem::new(def.name.to_string(), move |window, cx| {
            entity.update(cx, |root, cx| root.with_part(item_actions::at, window, cx, |_, wcx| toggle_tag(&tag, wcx)));
        })
        .dot(def.color.to_rgba())
        .enabled(writable && !selection.is_empty());
        entry = match selection.check(list.bit(&def.id())) {
            TagCheck::None => entry.checked(false),
            TagCheck::All => entry.checked(true),
            TagCheck::Some => entry.partly_checked(),
        };
        if let Some(&slot) = TagSlot::ALL.get(pos) {
            entry =
                entry.shortcut(crate::commands::keymap::applying(Cmd::ToggleTag(slot), cx).map(AsKeystroke::keystroke));
        }
        entries.push(entry.into());
    }
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    for cmd in [Cmd::NewTag, Cmd::EditTags] {
        let entity = entity.clone();
        let run =
            move |window: &mut Window, cx: &mut App| entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        entries.push(crate::command_menu::item(Command::get(cmd), run, cx).into());
    }
    Submenu::new(t("common.tags"), entries).into()
}

/// "Tags ▸" for one item of the navigation pane at `path`: every tag with its color, which puts the tag on the item
/// or takes it off when it carries it, then "Edit tags…". Without check marks: the item's tags are read on a worker
/// when one is chosen, never while the menu opens.
pub(super) fn item_tags_menu(path: PathBuf, entity: &Entity<Root>, cx: &App) -> MenuEntry {
    let list = SettingsStore::read(cx).list.tags.clone().unwrap_or_default();
    let mut entries = Vec::with_capacity(list.len() + 2);
    for def in list.iter() {
        let (entity, tag, path) = (entity.clone(), def.id(), path.clone());
        let entry = MenuItem::new(def.name.to_string(), move |window, cx| {
            let (tag, path) = (tag.clone(), path.clone());
            entity.update(cx, |root, cx| {
                root.with_part(item_actions::at, window, cx, |_, wcx| {
                    tag_paths(vec![path], TagChange::Toggle(tag), wcx)
                })
            });
        })
        .dot(def.color.to_rgba())
        .into();
        entries.push(entry);
    }
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    let edit = entity.clone();
    let run = move |window: &mut Window, cx: &mut App| {
        edit.update(cx, |root, cx| root.run_command(Cmd::EditTags, window, cx))
    };
    entries.push(crate::command_menu::item(Command::get(Cmd::EditTags), run, cx).into());
    Submenu::new(t("common.tags"), entries).into()
}

/// Ctrl+Alt+1 … 9: the tag at `slot` of the tag list.
pub(super) fn toggle_tag_at(slot: TagSlot, wcx: &mut WinCx<'_, '_>) {
    let list = SettingsStore::read(wcx.cx).list.tags.as_ref();
    if let Some(tag) = list.and_then(|l| l.nth(slot.index())).map(TagDef::id) {
        toggle_tag(&tag, wcx);
    }
}

/// Adds `tag` to the selected items, or removes it when every one of them carries it.
pub(super) fn toggle_tag(tag: &TagId, wcx: &mut WinCx<'_, '_>) {
    let Some(list) = wcx.read.active_list() else { return };
    let bit = SettingsStore::read(wcx.cx).list.tags.as_ref().and_then(|l| l.bit(tag));
    let change = match list.read(wcx.cx).selection_tags().check(bit) {
        TagCheck::All => TagChange::Remove(tag.clone()),
        TagCheck::None | TagCheck::Some => TagChange::Add(tag.clone()),
    };
    change_selection(change, wcx);
}

/// Applies `change` to the selected items, on a worker.
fn change_selection(change: TagChange, wcx: &mut WinCx<'_, '_>) {
    let Some(pane) = wcx.read.active_pane() else { return };
    let (paths, read_only) = {
        let l = pane.read(wcx.cx).shown(wcx.cx);
        (l.targets().paths(), !l.tags_writable())
    };
    if !read_only {
        tag_paths(paths, change, wcx);
    }
}

/// Applies `change` to the items at `paths` on this computer (tags are stored only there), on a worker; an
/// undoable step. Items dropped on a tag in the navigation pane get it this way.
pub(super) fn tag_paths(paths: Vec<PathBuf>, change: TagChange, wcx: &mut WinCx<'_, '_>) {
    let paths: Vec<LocalPath> = paths.iter().filter_map(|p| crate::archive::local_path(p)).collect();
    if paths.is_empty() {
        return;
    }
    let store = filemar_platform::current().tags();
    let work = move || filemar_core::tags::write_change(store.as_ref(), paths, &change);
    filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "tagging", work, |root, done, window, cx| {
        if let Some(done) = done {
            root.with_part(item_actions::at, window, cx, |_, wcx| tagged(done, Undo::Record, wcx));
        }
    });
}

/// Whether a written change becomes an undoable step.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Undo {
    Record,
    /// Renaming or deleting a tag everywhere: the tag list changed with it, which undo does not put back.
    Skip,
}

/// A tagging worker is done: index, lists, undo step, errors in the status bar.
fn tagged(done: TagWriteResult, undo: Undo, wcx: &mut WinCx<'_, '_>) {
    let paths: Vec<PathBuf> = done.changed.iter().map(|c| c.path.to_path_buf()).collect();
    let index = &TagIndexService::get(wcx.cx);
    for changed in &done.changed {
        index.send(crate::tag_index::Msg::Set(changed.path.clone(), changed.after.clone()));
    }
    follow_tags(&paths, wcx);
    if undo == Undo::Record {
        let previous = done.changed.into_iter().map(|c| (c.path, c.before)).collect();
        wcx.later(file_ops::at, move |t, wcx| t.record_undo(UndoEntry::Tags { previous }, wcx));
    }
    let errors = &done.failed;
    if let [(path, e), ..] = &errors[..] {
        let text = match errors.len() {
            1 => filemar_i18n::tf!("tags.could_not_tag", path.display(), e),
            n => filemar_i18n::tn!("tags.could_not_tag_items", n, n, e),
        };
        wcx.request(WindowRequest::Message(Notice::error(text)));
    }
    wcx.request(WindowRequest::Notify);
}

/// Tags of `paths` changed: tag views are read again (untagged items leave them), other lists read the tags of
/// the items they show.
fn follow_tags(paths: &[PathBuf], wcx: &mut WinCx<'_, '_>) {
    for list in wcx.read.all_lists() {
        list.update(wcx.cx, |l, cx| {
            if l.in_tag_view() {
                l.refresh(cx);
            } else {
                l.tags_written(paths);
            }
        });
    }
}

/// "Delete tag…": asks first (the files lose the tag; that cannot be undone), then removes it everywhere.
pub(super) fn ask_delete_tag(tag: &TagId, wcx: &mut WinCx<'_, '_>) {
    let title = filemar_i18n::tf!("tags.delete_tag_question", tag);
    let text = t("tags.delete_tag_explained");
    let confirm = wcx.cx.new(|cx| Confirm::proceed(title, text, t("tags.delete_tag"), cx).dangerous());
    let tag = tag.clone();
    let answer = move |_: &mut ItemActions, answer, wcx: &mut WinCx<'_, '_>| {
        if answer == Proceed::Go {
            delete_tag(&tag, wcx);
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, item_actions::at, answer)));
}

/// `tag` leaves the tag list and every file the tag index knows to carry it.
fn delete_tag(tag: &TagId, wcx: &mut WinCx<'_, '_>) {
    SettingsStore::change(wcx.cx, |s| {
        if let Some(list) = s.list.tags.as_mut() {
            list.remove(tag);
        }
    });
    wcx.cx.refresh_windows();
    rewrite_tag(TagChange::Remove(tag.clone()), wcx);
}

/// Applies `change` (a renamed or deleted tag) to every file the tag index knows to carry the tag, on a worker.
fn rewrite_tag(change: TagChange, wcx: &mut WinCx<'_, '_>) {
    let tag = match &change {
        TagChange::Remove(tag) | TagChange::Rename { from: tag, .. } => tag.clone(),
        TagChange::Add(_) | TagChange::Toggle(_) => return,
    };
    let store = filemar_platform::current().tags();
    let work = move || filemar_core::tags::write_change(store.as_ref(), crate::tag_index::items_with(&tag), &change);
    filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "retag", work, |root, done, window, cx| {
        if let Some(done) = done {
            root.with_part(item_actions::at, window, cx, |_, wcx| tagged(done, Undo::Skip, wcx));
        }
    });
}

/// "New tag…" (`old = None`) or "Edit tag…" of the tag `old`: name and color.
pub(super) fn edit_tag(old: Option<TagId>, wcx: &mut WinCx<'_, '_>) {
    use crate::dialogs::tag_edit::{TagEdit, TagEditEvent};
    let list = SettingsStore::read(wcx.cx).list.tags.clone().unwrap_or_default();
    let color = old.as_ref().and_then(|o| list.get(o)).map_or_else(|| list.unused_color(), |d| d.color);
    let window = &mut *wcx.window;
    let dialog = wcx.cx.new(|cx| TagEdit::new(old, list, color, window, cx));
    let answer = |_: &mut ItemActions, e: &TagEditEvent, wcx: &mut WinCx<'_, '_>| {
        wcx.request(WindowRequest::CloseDialog);
        if let TagEditEvent::Done { old, name, color } = e {
            tag_edited(old.as_ref(), name, *color, wcx);
        }
    };
    let ask = Ask::new(dialog, Kind::Other, false, |_| Some(TagEditEvent::Cancel), item_actions::at, answer);
    wcx.request(WindowRequest::Dialog(ask));
}

/// "New tag" / "Edit tag" was answered: the tag list takes the tag (renamed and recolored in place); a new tag
/// goes to the selection right away.
pub(super) fn tag_edited(old: Option<&TagId>, name: &TagName, color: Rgb, wcx: &mut WinCx<'_, '_>) {
    let def = TagDef { name: name.clone(), color };
    let new = def.id();
    SettingsStore::change(wcx.cx, |s| s.list.tags.get_or_insert_with(Default::default).put(old, def));
    wcx.cx.refresh_windows();
    match old {
        None => change_selection(TagChange::Add(new), wcx),
        // A new name goes into every file carrying the tag.
        Some(old) if *old != new => rewrite_tag(TagChange::Rename { from: old.clone(), to: new }, wcx),
        Some(_) => {}
    }
}

/// The window's [`TagHost`] for the settings' Tags page.
pub(super) fn window_tags(root: WeakEntity<Root>) -> std::rc::Rc<dyn TagHost> {
    std::rc::Rc::new(WindowTags(root))
}

struct WindowTags(WeakEntity<Root>);

impl TagHost for WindowTags {
    fn rename(&self, old: &TagId, new: &TagName, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| {
            let color =
                SettingsStore::read(cx).list.tags.as_ref().map_or_else(filemar_core::tags::gray, |l| l.color_of(old));
            root.with_part(item_actions::at, window, cx, |_, wcx| tag_edited(Some(old), new, color, wcx));
        });
    }

    fn delete(&self, tag: &TagId, window: &mut Window, cx: &mut App) {
        let _ =
            self.0.update(cx, |root, cx| root.with_part(item_actions::at, window, cx, |_, wcx| delete_tag(tag, wcx)));
    }
}
