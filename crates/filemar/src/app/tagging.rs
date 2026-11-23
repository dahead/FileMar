//! Tagging the selection: "Tags ▸" in the context menu and the Edit menu (every tag with its color, checked when all
//! selected items carry it, a dash when some do, then "New tag…"), Ctrl+Alt+1…9 for the first nine tags and the
//! palette's tag entries. Tags are written on a worker; the step can be undone, and the tag index and the lists
//! showing the items follow.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::prefs::tags::TagHost;
use crate::shared::Shared;
use crate::widgets::controls::rgb;
use crate::widgets::menu::MenuEntry;
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::i18n::t;
use filemar_core::tags::{self, TagDef};
use filemar_core::undo::UndoEntry;
use gpui::{App, AppContext as _, BorrowAppContext as _, Context, Entity, WeakEntity};
use std::path::PathBuf;

/// What a tagging worker did: (path, tags before) of the changed items, (path, tags now), (path, error).
type Tagged = (Vec<(PathBuf, Option<String>)>, Vec<(PathBuf, Option<String>)>, Vec<(PathBuf, String)>);

/// "Tags ▸" for the selection of the active list.
pub(super) fn tags_menu(root: &Root, entity: &Entity<Root>, cx: &App) -> MenuEntry {
    let defs = Shared::get(cx).settings.tags.as_deref().unwrap_or_default();
    let (writable, (total, counts)) = root
        .active_list()
        .map(|l| {
            let l = l.read(cx);
            (l.tags_writable(), l.selection_tag_counts())
        })
        .unwrap_or_default();
    let mut entries = Vec::with_capacity(defs.len() + 2);
    for (pos, def) in defs.iter().enumerate() {
        let (entity, name) = (entity.clone(), def.name.clone());
        let mut entry = MenuEntry::item(def.name.clone(), move |_, cx| {
            entity.update(cx, |root, cx| root.toggle_tag(&name, cx));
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
            entry = entry.shortcut(Command::get(Cmd::ToggleTag(n)).shortcut_label());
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
            .shortcut(command.shortcut_label()),
        );
    }
    MenuEntry::Submenu { label: t("common.tags").into(), entries }
}

/// The first palette color no tag has yet (the first one when all are taken).
pub(super) fn unused_color(defs: &[TagDef]) -> Rgb {
    PALETTE.iter().map(|(_, c)| *c).find(|c| defs.iter().all(|d| d.color != *c)).unwrap_or(PALETTE[0].1)
}

impl Root {
    /// Ctrl+Alt+`n`: the tag at list position `n` (1–9).
    pub(super) fn toggle_tag_at(&mut self, n: u8, cx: &mut Context<Self>) {
        let defs = Shared::get(cx).settings.tags.as_deref().unwrap_or_default();
        if let Some(def) = defs.get(usize::from(n).wrapping_sub(1)) {
            let name = def.name.clone();
            self.toggle_tag(&name, cx);
        }
    }

    /// Adds the tag `name` to the selected items, or removes it when every one of them carries it.
    pub(super) fn toggle_tag(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let defs = Shared::get(cx).settings.tags.as_deref().unwrap_or_default();
        let (total, counts) = list.read(cx).selection_tag_counts();
        let carrying = tags::position(defs, name).and_then(|p| counts.get(p).copied()).unwrap_or(0);
        self.set_tag(name, carrying < total, cx);
    }

    /// Adds (`on`) or removes the tag `name` on the selected items, on a worker.
    pub(super) fn set_tag(&mut self, name: &str, on: bool, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let (paths, read_only) = {
            let l = list.read(cx);
            (l.selected_paths(), !l.tags_writable())
        };
        if !read_only {
            self.set_tag_on(paths, name, on, cx);
        }
    }

    /// Items dropped on a tag in the navigation pane get it.
    pub fn tag_paths(&mut self, paths: Vec<PathBuf>, name: &str, cx: &mut Context<Self>) {
        self.set_tag_on(paths, name, true, cx);
    }

    /// Adds (`on`) or removes the tag `name` on `paths`, on a worker; an undoable step.
    fn set_tag_on(&mut self, paths: Vec<PathBuf>, name: &str, on: bool, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let store = Shared::get(cx).platform.tags();
        let name = name.to_owned();
        let (tx, rx) = futures::channel::oneshot::channel::<Tagged>();
        crate::dialogs::spawn_worker("tagging", move || {
            let (mut before, mut now, mut errors) = (Vec::new(), Vec::new(), Vec::new());
            for path in paths {
                let result = store.read(&path).and_then(|old| {
                    let new = tags::edit(old.as_deref(), &name, on);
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
            let _ = tx.send((before, now, errors));
        });
        cx.spawn(async move |root, cx| {
            if let Ok(done) = rx.await {
                let _ = root.update(cx, |root, cx| root.tagged(done, cx));
            }
        })
        .detach();
    }

    /// A tagging worker is done: index, lists, undo step, errors in the status bar.
    fn tagged(&mut self, (before, now, errors): Tagged, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = now.iter().map(|(p, _)| p.clone()).collect();
        let index = &Shared::get(cx).tag_index;
        for (path, value) in now {
            index.send(crate::tag_index::Msg::Set(path, value));
        }
        self.follow_tags(&paths, cx);
        self.record_undo(UndoEntry::Tags { previous: before }, cx);
        match &errors[..] {
            [] => {}
            [(path, e)] => self.show_message(filemar_core::tf!("tags.could_not_tag", path.display(), e), true, cx),
            [(_, e), ..] => self.show_message(
                filemar_core::tn!("tags.could_not_tag_items", errors.len(), errors.len(), e),
                true,
                cx,
            ),
        }
        cx.notify();
    }

    /// Tags of `paths` changed: tag views are read again (untagged items leave them), other lists read the tags of
    /// the items they show.
    fn follow_tags(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        for list in self.all_lists() {
            list.update(cx, |l, cx| {
                if l.in_tag_view() {
                    l.refresh(cx);
                } else {
                    l.tags_written(paths);
                }
            });
        }
    }

    /// "Delete tag…": asks first (the files lose the tag; that cannot be undone), then removes it everywhere.
    pub(super) fn ask_delete_tag(&mut self, name: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let title = filemar_core::tf!("tags.delete_tag_question", name);
        let buttons = vec![t("tags.delete_tag").into(), t("common.cancel").into()];
        let text = t("tags.delete_tag_explained");
        let confirm = cx.new(|cx| crate::dialogs::confirm::Confirm::new(title, text, buttons, cx).dangerous());
        let name = name.to_owned();
        self.open_confirm(
            confirm,
            move |root, answer, _, cx| {
                if answer == 0 {
                    root.delete_tag(&name, cx);
                }
            },
            window,
            cx,
        );
    }

    /// The tag `name` leaves the tag list and every file the tag index knows to carry it.
    pub(super) fn delete_tag(&mut self, name: &str, cx: &mut Context<Self>) {
        cx.update_global::<Shared, _>(|s, _| {
            if let Some(defs) = s.settings.tags.as_mut() {
                defs.retain(|d| d.name != name);
            }
            s.save_settings();
        });
        cx.refresh_windows();
        self.rewrite_tag(name, None, cx);
    }

    /// Renames the tag `old` to `new` (`None`: removes it) in every file the tag index knows to carry it, on a
    /// worker.
    fn rewrite_tag(&mut self, old: &str, new: Option<String>, cx: &mut Context<Self>) {
        let store = Shared::get(cx).platform.tags();
        let old = old.to_owned();
        let (tx, rx) = futures::channel::oneshot::channel::<Tagged>();
        crate::dialogs::spawn_worker("retag", move || {
            let (mut now, mut errors) = (Vec::new(), Vec::new());
            for (path, _) in crate::tag_index::items_with(&old) {
                let result = store.read(&path).and_then(|value| {
                    let Some(value) = value.filter(|v| tags::has(v, &old)) else { return Ok(None) };
                    let changed = match &new {
                        Some(new) => tags::renamed(&value, &old, new).filter(|v| !v.is_empty()),
                        None => tags::edit(Some(&value), &old, false),
                    };
                    store.write(&path, changed.as_deref()).map(|()| Some(changed))
                });
                match result {
                    Ok(Some(value)) => now.push((path, value)),
                    Ok(None) => {}
                    Err(e) => errors.push((path, e.to_string())),
                }
            }
            let _ = tx.send((Vec::new(), now, errors));
        });
        cx.spawn(async move |root, cx| {
            if let Ok((_, now, errors)) = rx.await {
                let _ = root.update(cx, |root, cx| {
                    let paths: Vec<PathBuf> = now.iter().map(|(p, _)| p.clone()).collect();
                    let index = &Shared::get(cx).tag_index;
                    for (path, value) in now {
                        index.send(crate::tag_index::Msg::Set(path, value));
                    }
                    root.follow_tags(&paths, cx);
                    if let [(path, e), ..] = &errors[..] {
                        let text = match errors.len() {
                            1 => filemar_core::tf!("tags.could_not_tag", path.display(), e),
                            n => filemar_core::tn!("tags.could_not_tag_items", n, n, e),
                        };
                        root.show_message(text, true, cx);
                    }
                });
            }
        })
        .detach();
    }

    /// "New tag" / "Edit tag" was answered: the tag list takes the tag (renamed and recolored in place); a new tag
    /// goes to the selection right away.
    pub(super) fn tag_edited(&mut self, old: Option<&str>, name: &str, color: Rgb, cx: &mut Context<Self>) {
        cx.update_global::<Shared, _>(|s, _| {
            let defs = s.settings.tags.get_or_insert_with(Vec::new);
            match old.and_then(|o| tags::position(defs, o)) {
                Some(pos) => defs[pos] = TagDef { name: name.to_owned(), color },
                None => defs.push(TagDef { name: name.to_owned(), color }),
            }
            s.save_settings();
        });
        cx.refresh_windows();
        match old {
            None => self.set_tag(name, true, cx),
            // A new name goes into every file carrying the tag.
            Some(old) if old != name => self.rewrite_tag(old, Some(name.to_owned()), cx),
            Some(_) => {}
        }
    }
}

/// The window's [`TagHost`] for the settings' Tags page.
pub(super) fn window_tags(root: WeakEntity<Root>) -> std::rc::Rc<dyn TagHost> {
    std::rc::Rc::new(WindowTags(root))
}

struct WindowTags(WeakEntity<Root>);

impl TagHost for WindowTags {
    fn rename(&self, old: &str, new: &str, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| {
            let color = Shared::get(cx).settings.tags.iter().flatten().find(|d| d.name == old).map(|d| d.color);
            root.tag_edited(Some(old), new, color.unwrap_or_else(tags::gray), cx);
        });
    }

    fn delete(&self, name: &str, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| root.delete_tag(name, cx));
    }
}
