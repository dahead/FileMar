//! The worker's jobs that change files: toggling a tag on items, renaming and deleting a tag everywhere the index
//! knows it. Afterwards the index is saved, the folders of the changed items and the virtual folders are read
//! again, and the status bar says what happened – or why a file could not take its tags.

use crate::attrs;
use crate::shared::Shared;
use crate::worker::{for_each_path, parents, publish_folder};
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// What went wrong while writing tags.
#[derive(Default)]
struct Failures {
    /// Files on a file system without attributes.
    unsupported: Vec<String>,
    /// Other errors: (file, error).
    other: Vec<(String, String)>,
}

impl Failures {
    fn note(&mut self, path: &Path, e: &std::io::Error) {
        let name = path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
        if attrs::unsupported(e) {
            self.unsupported.push(name);
        } else {
            self.other.push((name, e.to_string()));
        }
    }

    /// Tells the user; true when something failed.
    fn report(&self, shared: &Shared) -> bool {
        let text = match (self.unsupported.first(), self.other.first()) {
            (Some(name), _) => shared.text(
                "“{}” cannot hold tags: its file system has no room for them (e.g. FAT, exFAT or some network shares).",
                &[name],
            ),
            (None, Some((name, error))) => shared.text("Cannot change the tags of “{}”: {}", &[name, error]),
            (None, None) => return false,
        };
        shared.host.show_status(&text, true);
        true
    }
}

/// Adds `tag` to the items of `paths` that lack it; when all have it, removes it from all.
pub fn toggle(shared: &Shared, paths: &[String], tag: &str, stop: &AtomicBool) {
    let current: Vec<Vec<String>> = paths.iter().map(|p| attrs::read(Path::new(p)).unwrap_or_default()).collect();
    let remove = !current.is_empty() && current.iter().all(|tags| tags.iter().any(|t| t == tag));
    let mut failures = Failures::default();
    let mut changed: Vec<(String, Vec<String>)> = Vec::new();
    let mut tags_of = paths.iter().zip(current);
    for_each_path(shared, &shared.host.translate("Changing tags"), paths, stop, |path| {
        let Some((p, mut tags)) = tags_of.next() else { return };
        if remove {
            tags.retain(|t| t != tag);
        } else if tags.iter().any(|t| t == tag) {
            return;
        } else {
            tags.push(tag.to_owned());
        }
        match attrs::write(path, &tags) {
            Ok(()) => changed.push((p.clone(), tags)),
            Err(e) => failures.note(path, &e),
        }
    });
    finish(shared, &changed, stop);
    if !failures.report(shared) {
        let n = changed.len();
        let text = if remove {
            match n {
                1 => shared.text("Removed the tag “{}” from 1 item", &[tag]),
                _ => shared.text("Removed the tag “{}” from {} items", &[tag, &n.to_string()]),
            }
        } else {
            shared.count(n, "Tagged 1 item with “{}”", "Tagged {} items with “{}”", &[tag])
        };
        shared.host.show_status(&text, false);
    }
}

/// Renames tag `old` to `new`: in the definitions, the marks and every file the index knows to have it.
pub fn rename(shared: &Shared, old: &str, new: &str, stop: &AtomicBool) {
    let paths = shared.store().items(Some(old));
    let mut failures = Failures::default();
    let mut changed: Vec<(String, Vec<String>)> = Vec::new();
    for_each_path(shared, &shared.host.translate("Renaming a tag"), &paths, stop, |path| {
        // A file that cannot be reached keeps the old name, in the file and in the index, and the user hears of it.
        let mut tags = match attrs::read(path) {
            Ok(tags) => tags,
            Err(e) => return failures.note(path, &e),
        };
        if !tags.iter().any(|t| t == old) {
            return;
        }
        for t in tags.iter_mut().filter(|t| *t == old) {
            *t = new.to_owned();
        }
        let tags = attrs::parse(&attrs::format(&tags));
        match attrs::write(path, &tags) {
            Ok(()) => changed.push((path.to_string_lossy().into_owned(), tags)),
            Err(e) => failures.note(path, &e),
        }
    });
    {
        let mut store = shared.store();
        store.rename(old, new);
        if let Some(tag) = store.tag(new).cloned() {
            shared.register_tag(&tag);
        }
        let _ = store.save_tags();
    }
    finish(shared, &changed, stop);
    republish_recent(shared, stop);
    if !failures.report(shared) {
        shared.host.show_status(&shared.text("Renamed the tag “{}” to “{}”", &[old, new]), false);
    }
}

/// Removes tag `name` from every file the index knows to have it and forgets the tag.
pub fn delete(shared: &Shared, name: &str, stop: &AtomicBool) {
    let paths = shared.store().items(Some(name));
    let mut failures = Failures::default();
    let mut changed: Vec<(String, Vec<String>)> = Vec::new();
    for_each_path(shared, &shared.host.translate("Deleting a tag"), &paths, stop, |path| {
        let mut tags = match attrs::read(path) {
            Ok(tags) => tags,
            Err(e) => return failures.note(path, &e),
        };
        tags.retain(|t| t != name);
        match attrs::write(path, &tags) {
            Ok(()) => changed.push((path.to_string_lossy().into_owned(), tags)),
            Err(e) => failures.note(path, &e),
        }
    });
    {
        let mut store = shared.store();
        if let Some(tag) = store.delete(name) {
            shared.unregister_tag(&tag);
        }
        let _ = store.save_tags();
    }
    finish(shared, &changed, stop);
    republish_recent(shared, stop);
    if !failures.report(shared) {
        shared.host.show_status(&shared.text("Deleted the tag “{}”", &[name]), false);
    }
}

/// Records the changed items, saves the index and reads their folders and the virtual folders again.
fn finish(shared: &Shared, changed: &[(String, Vec<String>)], stop: &AtomicBool) {
    {
        let mut store = shared.store();
        for (path, tags) in changed {
            store.set_item(path, tags.clone());
        }
        let _ = store.save_index();
        shared.publish_sidebar(&store);
    }
    let paths: Vec<String> = changed.iter().map(|(p, _)| p.clone()).collect();
    for folder in parents(&paths) {
        publish_folder(shared, &folder, stop);
    }
    shared.refresh_views();
}

/// Reads the folders shown lately again (their marks name tags whose look changed).
fn republish_recent(shared: &Shared, stop: &AtomicBool) {
    for folder in shared.recent() {
        publish_folder(shared, &folder, stop);
    }
}
