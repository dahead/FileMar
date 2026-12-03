//! Tagging the selection, functions over the window's context (the item actions part owns the commands): "Tags ▸" in
//! the context menu and the Edit menu (every tag with its color, checked when all selected items carry it, a dash when
//! some do, then "New tag…"), Ctrl+Alt+1…9 for the first nine tags and the palette's tag entries; new, edited and
//! deleted tags. Tags are written on a worker whose result comes back through the item actions part; the step can be
//! undone, and the tag index and the lists showing the items follow.

use super::Root;
use super::dialog::{Ask, Kind};
use super::file_ops;
use super::item_actions;
use super::item_actions::ItemActions;
use super::part::{WinCx, WinRead, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::prefs::TagHost;
use crate::tag_index::TagIndexService;
use crate::widgets::menu::MenuEntry;
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::tags::{self, TagChange, TagDef};
use filemar_core::undo::UndoEntry;
use filemar_i18n::t;
use filemar_ui_base::theme::rgb;
use gpui::{App, AppContext as _, Entity, WeakEntity, Window};
use std::path::PathBuf;

/// What a tagging worker did: (path, tags before) of the changed items, (path, tags now), (path, error).
type Tagged = (Vec<(PathBuf, Option<String>)>, Vec<(PathBuf, Option<String>)>, Vec<(PathBuf, String)>);

/// "Tags ▸" for the selection of the active list.
pub(super) fn tags_menu(read: WinRead<'_>, entity: &Entity<Root>, cx: &App) -> MenuEntry {
    let defs = SettingsStore::read(cx).list.tags.as_deref().unwrap_or_default();
    let (writable, (total, counts)) = read
        .active_list()
        .map(|l| {
            let l = l.read(cx);
            (l.tags_writable(), l.selection_tag_counts())
        })
        .unwrap_or_default();
    let mut entries = Vec::with_capacity(defs.len() + 2);
    for (pos, def) in defs.iter().enumerate() {
        let (entity, name) = (entity.clone(), def.name.clone());
        let mut entry = MenuEntry::item(def.name.clone(), move |window, cx| {
            entity.update(cx, |root, cx| root.with_part(item_actions::at, window, cx, |_, wcx| toggle_tag(&name, wcx)));
        })
        .dot(rgb(def.color))
        .enabled(writable && total > 0);
        let carrying = counts.get(pos).copied().unwrap_or(0);
        entry = match carrying {
            0 => entry.checked(false),
            n if n == total => entry.checked(true),
            _ => entry.partly_checked(),
        };
        if let Ok(n) = u8::try_from(pos + 1)
            && n <= 9
        {
            entry = entry.shortcut(crate::commands::keymap::shortcut_label(Cmd::ToggleTag(n), cx));
        }
        entries.push(entry);
    }
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    for cmd in [Cmd::NewTag, Cmd::EditTags] {
        let (command, entity) = (Command::get(cmd), entity.clone());
        entries.push(
            MenuEntry::item(command.text(), move |window, cx| {
                entity.update(cx, |root, cx| root.run_command(cmd, window, cx))
            })
            .shortcut(crate::commands::keymap::shortcut_label(command.id, cx)),
        );
    }
    MenuEntry::submenu(t("common.tags"), entries)
}

/// The first palette color no tag has yet (the first one when all are taken).
pub(super) fn unused_color(defs: &[TagDef]) -> Rgb {
    PALETTE.iter().map(|(_, c)| *c).find(|c| defs.iter().all(|d| d.color != *c)).unwrap_or(PALETTE[0].1)
}

/// Ctrl+Alt+`n`: the tag at list position `n` (1–9).
pub(super) fn toggle_tag_at(n: u8, wcx: &mut WinCx<'_, '_>) {
    let defs = SettingsStore::read(wcx.cx).list.tags.as_deref().unwrap_or_default();
    if let Some(def) = defs.get(usize::from(n).wrapping_sub(1)) {
        let name = def.name.clone();
        toggle_tag(&name, wcx);
    }
}

/// Adds the tag `name` to the selected items, or removes it when every one of them carries it.
pub(super) fn toggle_tag(name: &str, wcx: &mut WinCx<'_, '_>) {
    let Some(list) = wcx.read.active_list() else { return };
    let defs = SettingsStore::read(wcx.cx).list.tags.as_deref().unwrap_or_default();
    let (total, counts) = list.read(wcx.cx).selection_tag_counts();
    let carrying = tags::position(defs, name).and_then(|p| counts.get(p).copied()).unwrap_or(0);
    set_tag(name, if carrying < total { TagChange::Add } else { TagChange::Remove }, wcx);
}

/// Adds or removes the tag `name` on the selected items, on a worker.
fn set_tag(name: &str, change: TagChange, wcx: &mut WinCx<'_, '_>) {
    let Some(pane) = wcx.read.active_pane() else { return };
    let (paths, read_only) = {
        let l = pane.read(wcx.cx).shown(wcx.cx);
        (l.targets().paths(), !l.tags_writable())
    };
    if !read_only {
        tag_paths(paths, name, change, wcx);
    }
}

/// Adds or removes the tag `name` on `paths`, on a worker; an undoable step. Items dropped on a tag in the
/// navigation pane get it this way.
pub(super) fn tag_paths(paths: Vec<PathBuf>, name: &str, change: TagChange, wcx: &mut WinCx<'_, '_>) {
    if paths.is_empty() {
        return;
    }
    let store = filemar_platform::current().tags();
    let name = name.to_owned();
    let work = move || -> Tagged {
        let (mut before, mut now, mut errors) = (Vec::new(), Vec::new(), Vec::new());
        for path in paths {
            let result = store.read(&path).and_then(|old| {
                let new = tags::edit(old.as_deref(), &name, change);
                if new != old {
                    store.write(&path, new.as_deref())?;
                }
                Ok((old, new))
            });
            match result {
                Ok((old, new)) if old != new => {
                    before.push((path.clone(), old));
                    now.push((path, new));
                }
                Ok(_) => {}
                Err(e) => errors.push((path, e.to_string())),
            }
        }
        (before, now, errors)
    };
    filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "tagging", work, |root, done, window, cx| {
        if let Some(done) = done {
            root.with_part(item_actions::at, window, cx, |_, wcx| tagged(done, wcx));
        }
    });
}

/// A tagging worker is done: index, lists, undo step, errors in the status bar.
fn tagged((before, now, errors): Tagged, wcx: &mut WinCx<'_, '_>) {
    let paths: Vec<PathBuf> = now.iter().map(|(p, _)| p.clone()).collect();
    let index = &TagIndexService::get(wcx.cx);
    for (path, value) in now {
        index.send(crate::tag_index::Msg::Set(path, value));
    }
    follow_tags(&paths, wcx);
    wcx.later(file_ops::at, move |t, wcx| t.record_undo(UndoEntry::Tags { previous: before }, wcx));
    match &errors[..] {
        [] => {}
        [(path, e)] => {
            let text = filemar_i18n::tf!("tags.could_not_tag", path.display(), e);
            wcx.request(WindowRequest::Message(text, true));
        }
        [(_, e), ..] => {
            let text = filemar_i18n::tn!("tags.could_not_tag_items", errors.len(), errors.len(), e);
            wcx.request(WindowRequest::Message(text, true));
        }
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
pub(super) fn ask_delete_tag(name: &str, wcx: &mut WinCx<'_, '_>) {
    let title = filemar_i18n::tf!("tags.delete_tag_question", name);
    let buttons = vec![t("tags.delete_tag").into(), t("common.cancel").into()];
    let text = t("tags.delete_tag_explained");
    let confirm = wcx.cx.new(|cx| crate::dialogs::confirm::Confirm::new(title, text, buttons, cx).dangerous());
    let name = name.to_owned();
    let answer = move |_: &mut ItemActions, answer, wcx: &mut WinCx<'_, '_>| {
        if answer == 0 {
            delete_tag(&name, wcx);
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, item_actions::at, answer)));
}

/// The tag `name` leaves the tag list and every file the tag index knows to carry it.
fn delete_tag(name: &str, wcx: &mut WinCx<'_, '_>) {
    SettingsStore::change(wcx.cx, |s| {
        if let Some(defs) = s.list.tags.as_mut() {
            defs.retain(|d| d.name != name);
        }
    });
    wcx.cx.refresh_windows();
    rewrite_tag(name, None, wcx);
}

/// Renames the tag `old` to `new` (`None`: removes it) in every file the tag index knows to carry it, on a
/// worker.
fn rewrite_tag(old: &str, new: Option<String>, wcx: &mut WinCx<'_, '_>) {
    let store = filemar_platform::current().tags();
    let old = old.to_owned();
    let work = move || -> Tagged {
        let (mut now, mut errors) = (Vec::new(), Vec::new());
        for (path, _) in crate::tag_index::items_with(&old) {
            let result = store.read(&path).and_then(|value| {
                let Some(value) = value.filter(|v| tags::has(v, &old)) else { return Ok(None) };
                let changed = match &new {
                    Some(new) => tags::renamed(&value, &old, new).filter(|v| !v.is_empty()),
                    None => tags::edit(Some(&value), &old, TagChange::Remove),
                };
                store.write(&path, changed.as_deref()).map(|()| Some(changed))
            });
            match result {
                Ok(Some(value)) => now.push((path, value)),
                Ok(None) => {}
                Err(e) => errors.push((path, e.to_string())),
            }
        }
        (Vec::new(), now, errors)
    };
    filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "retag", work, |root, result, window, cx| {
        if let Some((_, now, errors)) = result {
            root.with_part(item_actions::at, window, cx, |_, wcx| retagged(now, errors, wcx));
        }
    });
}

/// A worker renaming or removing a tag in the files is done: index, lists, errors in the status bar.
fn retagged(now: Vec<(PathBuf, Option<String>)>, errors: Vec<(PathBuf, String)>, wcx: &mut WinCx<'_, '_>) {
    let paths: Vec<PathBuf> = now.iter().map(|(p, _)| p.clone()).collect();
    let index = &TagIndexService::get(wcx.cx);
    for (path, value) in now {
        index.send(crate::tag_index::Msg::Set(path, value));
    }
    follow_tags(&paths, wcx);
    if let [(path, e), ..] = &errors[..] {
        let text = match errors.len() {
            1 => filemar_i18n::tf!("tags.could_not_tag", path.display(), e),
            n => filemar_i18n::tn!("tags.could_not_tag_items", n, n, e),
        };
        wcx.request(WindowRequest::Message(text, true));
    }
}

/// "New tag…" (`old = None`) or "Edit tag…" of the tag `old`: name and color.
pub(super) fn edit_tag(old: Option<String>, wcx: &mut WinCx<'_, '_>) {
    use crate::dialogs::tag_edit::{TagEdit, TagEditEvent};
    let defs = SettingsStore::read(wcx.cx).list.tags.clone().unwrap_or_default();
    let current = old.as_deref().and_then(|o| defs.iter().find(|d| d.name == o));
    let (name, color) = match current {
        Some(d) => (d.name.clone(), d.color),
        None => (String::new(), unused_color(&defs)),
    };
    let window = &mut *wcx.window;
    let dialog = wcx.cx.new(|cx| TagEdit::new(old, &name, color, window, cx));
    let answer = |_: &mut ItemActions, e: &TagEditEvent, wcx: &mut WinCx<'_, '_>| {
        wcx.request(WindowRequest::CloseDialog);
        if let TagEditEvent::Done { old, name, color } = e {
            tag_edited(old.as_deref(), name, *color, wcx);
        }
    };
    let ask = Ask::new(dialog, Kind::Other, false, |_| Some(TagEditEvent::Cancel), item_actions::at, answer);
    wcx.request(WindowRequest::Dialog(ask));
}

/// "New tag" / "Edit tag" was answered: the tag list takes the tag (renamed and recolored in place); a new tag
/// goes to the selection right away.
pub(super) fn tag_edited(old: Option<&str>, name: &str, color: Rgb, wcx: &mut WinCx<'_, '_>) {
    SettingsStore::change(wcx.cx, |s| {
        let defs = s.list.tags.get_or_insert_with(Vec::new);
        match old.and_then(|o| tags::position(defs, o)) {
            Some(pos) => defs[pos] = TagDef { name: name.to_owned(), color },
            None => defs.push(TagDef { name: name.to_owned(), color }),
        }
    });
    wcx.cx.refresh_windows();
    match old {
        None => set_tag(name, TagChange::Add, wcx),
        // A new name goes into every file carrying the tag.
        Some(old) if old != name => rewrite_tag(old, Some(name.to_owned()), wcx),
        Some(_) => {}
    }
}

/// The window's [`TagHost`] for the settings' Tags page.
pub(super) fn window_tags(root: WeakEntity<Root>) -> std::rc::Rc<dyn TagHost> {
    std::rc::Rc::new(WindowTags(root))
}

struct WindowTags(WeakEntity<Root>);

impl TagHost for WindowTags {
    fn rename(&self, old: &str, new: &str, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| {
            let color = SettingsStore::read(cx).list.tags.iter().flatten().find(|d| d.name == old).map(|d| d.color);
            let color = color.unwrap_or_else(tags::gray);
            root.with_part(item_actions::at, window, cx, |_, wcx| tag_edited(Some(old), new, color, wcx));
        });
    }

    fn delete(&self, name: &str, window: &mut Window, cx: &mut App) {
        let _ =
            self.0.update(cx, |root, cx| root.with_part(item_actions::at, window, cx, |_, wcx| delete_tag(name, wcx)));
    }
}
