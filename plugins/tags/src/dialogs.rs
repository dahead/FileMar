//! The plugin's dialogs, drawn by filemar: "Tags …" (pick a tag to add it to the selected items or remove it, or
//! make a new one; a tag all of them have is marked ✓, one some have –), a new tag's name and color, renaming, recoloring and deleting a tag. A dialog answers later as
//! an event; [`Dialogs`] remembers what each open dialog is for.

use crate::shared::Shared;
use crate::store::{COLORS, invalid_name};
use crate::worker::{Job, Worker};
use filemar_plugin_api::{Control, ControlKind, DialogId, Form, Level};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

/// Most selected items whose current tags "Tags …" reads to show which tags they have.
const READ_AT_MOST: usize = 500;
/// The one control of each dialog: a name, or the picked entry (its index as the value).
pub const VALUE: &str = "value";

/// What an open dialog is for.
pub enum Pending {
    /// "Tags …": the items and the tags in the order of the choices (the last choice is "New tag …").
    Pick {
        paths: Vec<String>,
        tags: Vec<String>,
    },
    /// The new tag's name; the items get it once it exists.
    NewName {
        paths: Vec<String>,
    },
    NewColor {
        name: String,
        paths: Vec<String>,
    },
    Rename(String),
    Recolor(String),
    Delete(String),
}

/// The open dialogs. Shared with the worker, which shows "Tags …" after reading the items' tags.
pub type Open = Mutex<HashMap<DialogId, Pending>>;

fn lock(open: &Open) -> std::sync::MutexGuard<'_, HashMap<DialogId, Pending>> {
    open.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shows `form` and remembers what it is for. The lock is held meanwhile, so its answer finds it.
fn show(shared: &Shared, form: &Form<'_>, pending: Pending) {
    let mut open = lock(&shared.dialogs);
    match shared.host.show_form(form) {
        Ok(id) => {
            open.insert(id, pending);
        }
        Err(e) => shared.host.warn(&format!("cannot show a dialog: {e}")),
    }
}

/// "Tags …" for `paths`: every tag, marked when all (✓) or some (–) of the items have it, then "New tag …".
/// Reads the items' tags: on the worker only (a share that does not answer must not hold up the plugin's thread,
/// which filemar gives a time limit).
pub fn pick(shared: &Shared, paths: Vec<String>) {
    let current: Vec<Vec<String>> = if paths.len() <= READ_AT_MOST {
        paths.iter().map(|p| crate::attrs::read(Path::new(p)).unwrap_or_default()).collect()
    } else {
        Vec::new()
    };
    let tags: Vec<String> = shared.store().tags.iter().map(|t| t.name.clone()).collect();
    let mut choices: Vec<String> = tags
        .iter()
        .map(|tag| {
            let having = current.iter().filter(|c| c.contains(tag)).count();
            match having {
                0 => tag.clone(),
                n if n == current.len() => format!("{tag}   ✓"),
                _ => format!("{tag}   –"),
            }
        })
        .collect();
    choices.push(shared.host.translate("New tag …"));
    let text =
        shared.host.translate("Pick a tag to add it to the selected items, or to remove it when they all have it.");
    let title = shared.host.translate("Tags");
    with_choice(&choices, 0, |control| {
        show(
            shared,
            &Form { title: &title, text: &text, controls: &[control], ..Form::default() },
            Pending::Pick { paths, tags },
        );
    });
}

/// Calls `f` with a drop-down of `labels` whose values are their indexes, `selected` picked.
fn with_choice(labels: &[String], selected: usize, f: impl FnOnce(Control<'_>)) {
    let values: Vec<String> = (0..labels.len()).map(|i| i.to_string()).collect();
    let choices: Vec<(&str, &str)> = values.iter().zip(labels).map(|(v, l)| (v.as_str(), l.as_str())).collect();
    let value = selected.to_string();
    f(Control { id: VALUE, kind: ControlKind::Choice(&choices), value: &value, ..Control::default() });
}

/// A dialog with a text field for a name, starting with `value`.
fn name_form(shared: &Shared, title: &str, text: &str, value: &str, placeholder: &str, pending: Pending) {
    let field = Control { id: VALUE, value, placeholder, required: true, ..Control::default() };
    show(shared, &Form { title, text, controls: &[field], ..Form::default() }, pending);
}

/// The dialogs the plugin's thread shows and the answers to all of them.
#[derive(Default)]
pub struct Dialogs;

impl Dialogs {
    /// Asks for a new tag's name; `paths` get the tag once it exists.
    pub fn new_tag(&mut self, shared: &Shared, paths: Vec<String>) {
        let (title, text, example) = (
            shared.host.translate("New tag"),
            shared.host.translate("Name of the new tag:"),
            shared.host.translate("e.g. Work"),
        );
        name_form(shared, &title, &text, "", &example, Pending::NewName { paths });
    }

    pub fn rename(&mut self, shared: &Shared, tag: String) {
        let (title, text) = (shared.host.translate("Rename tag"), shared.text("New name of “{}”:", &[&tag]));
        name_form(shared, &title, &text, &tag, "", Pending::Rename(tag.clone()));
    }

    pub fn recolor(&mut self, shared: &Shared, tag: String) {
        let current = shared.store().tag(&tag).map(|t| t.color);
        let selected = COLORS.iter().position(|(_, c)| Some(*c) == current).unwrap_or(0);
        self.choose_color(
            shared,
            &shared.host.translate("Change tag color"),
            &tag,
            selected,
            Pending::Recolor(tag.clone()),
        );
    }

    pub fn delete(&mut self, shared: &Shared, tag: String) {
        let n = shared.store().counts().get(tag.as_str()).copied().unwrap_or(0);
        let title = shared.host.translate("Delete tag");
        let text = match n {
            1 => shared.text("Delete the tag “{}”? It is removed from the item filemar knows to have it.", &[&tag]),
            n => shared.text(
                "Delete the tag “{}”? It is removed from the {} items filemar knows to have it.",
                &[&tag, &n.to_string()],
            ),
        };
        let buttons = [shared.host.translate("Delete"), shared.host.translate("Cancel")];
        let buttons: Vec<&str> = buttons.iter().map(String::as_str).collect();
        let form = Form { title: &title, text: &text, level: Level::Warning, buttons: &buttons, ..Form::default() };
        show(shared, &form, Pending::Delete(tag));
    }

    fn choose_color(&mut self, shared: &Shared, title: &str, tag: &str, selected: usize, pending: Pending) {
        let names: Vec<String> = COLORS.iter().map(|(n, _)| shared.host.translate(n)).collect();
        let text = shared.text("Color of “{}”:", &[tag]);
        with_choice(&names, selected, |control| {
            show(shared, &Form { title, text: &text, controls: &[control], ..Form::default() }, pending);
        });
    }

    fn error(shared: &Shared, title: &str, text: &str) {
        let (title, text) = (shared.host.translate(title), shared.host.translate(text));
        let _ = shared.host.show_form(&Form { title: &title, text: &text, level: Level::Error, ..Form::default() });
    }

    /// A dialog was closed (`button` `None`: cancelled) with `value` in its control [`VALUE`]. Only the default
    /// button (0) changes anything: an answer is never taken from the text or the chosen entry alone.
    pub fn answer(&mut self, shared: &Shared, worker: &Worker, id: DialogId, button: Option<usize>, value: &str) {
        let Some(pending) = lock(&shared.dialogs).remove(&id) else { return };
        if button != Some(0) {
            return;
        }
        let (text, choice) = (value, value.parse::<usize>().ok());
        match pending {
            Pending::Pick { paths, tags } => match choice {
                Some(i) if i < tags.len() => worker.send(Job::Toggle { paths, tag: tags[i].clone() }),
                Some(_) => self.new_tag(shared, paths),
                None => {}
            },
            Pending::NewName { paths } => {
                let name = text.trim();
                if let Some(why) = invalid_name(name) {
                    return Self::error(shared, "New tag", why);
                }
                if shared.store().tag(name).is_some() {
                    return Self::error(shared, "New tag", "A tag of this name exists already.");
                }
                let free = COLORS.iter().position(|(_, c)| shared.store().tags.iter().all(|t| t.color != *c));
                let pending = Pending::NewColor { name: name.to_owned(), paths };
                self.choose_color(shared, &shared.host.translate("New tag"), name, free.unwrap_or(0), pending);
            }
            Pending::NewColor { name, paths } => {
                let Some(i) = choice else { return };
                let tag = {
                    let mut store = shared.store();
                    let tag = store.add_tag(&name, COLORS[i.min(COLORS.len() - 1)].1);
                    let _ = store.save_tags();
                    shared.register_tag(&tag);
                    shared.publish_sidebar(&store);
                    tag
                };
                if !paths.is_empty() {
                    worker.send(Job::Toggle { paths, tag: tag.name });
                }
            }
            Pending::Rename(old) => {
                let new = text.trim();
                if new == old {
                    return;
                }
                if let Some(why) = invalid_name(new) {
                    return Self::error(shared, "Rename tag", why);
                }
                if shared.store().tag(new).is_some() {
                    return Self::error(shared, "Rename tag", "A tag of this name exists already.");
                }
                worker.send(Job::Rename { old, new: new.to_owned() });
            }
            Pending::Recolor(name) => {
                let Some(i) = choice else { return };
                let mut store = shared.store();
                if let Some(tag) = store.tags.iter_mut().find(|t| t.name == name) {
                    tag.color = COLORS[i.min(COLORS.len() - 1)].1;
                    let tag = tag.clone();
                    shared.register_tag(&tag);
                }
                let _ = store.save_tags();
                shared.publish_sidebar(&store);
                drop(store);
                worker.send(Job::Republish);
                shared.refresh_views();
            }
            Pending::Delete(name) => worker.send(Job::Delete(name)),
        }
    }
}
