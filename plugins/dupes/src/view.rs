//! The root "Duplicates" (`dupes://`): every file of the last result as a node that stands for the real file (its
//! value of the field [`PATH`]), each group named in the "Duplicate group" field ("Group 3 · 2 × 1.5 MB"), which the
//! level groups by – groups numbered by the space they waste, so the most wasteful come first. Listing touches no
//! file (it runs on the plugin's thread): a thread looks at the files afterwards ([`check_later`]), and when some are
//! gone or changed – also after a Delete in the level – the result follows and the level is listed again.

use crate::saved::{Saved, look};
use crate::shared::Shared;
use filemar_plugin_api::{Description, Node, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The root, its node types, its profile and its fields (one id space with the plugin's other contributions).
pub const ROOT: &str = "result";
pub const RESULT_TYPE: &str = "duplicates";
pub const COPY_TYPE: &str = "copy";
pub const PROFILE: &str = "copies";
pub const GROUP: &str = "group";
pub const SIZE: &str = "size";
pub const MODIFIED: &str = "modified";
pub const PATH: &str = "path";
/// The fields in the order of the profile, which the values of a node follow.
pub const FIELDS: [&str; 4] = [GROUP, SIZE, MODIFIED, PATH];

/// The files of the result as nodes: each named by its full path (stable across restarts), labelled with its name.
pub fn nodes(shared: &Shared, saved: &Saved) -> Vec<Node> {
    let groups = saved.groups.iter().filter(|g| g.listed());
    let mut out = Vec::with_capacity(saved.groups.iter().map(|g| g.files.len()).sum());
    for (k, group) in groups.enumerate() {
        let (k, n, size) = ((k + 1).to_string(), group.present().count().to_string(), shared.size(group.size));
        let label = shared.text("Group {} · {} × {}", &[&k, &n, &size]);
        for file in group.present() {
            let name = Path::new(&file.path).file_name().map(|n| n.to_string_lossy().into_owned());
            let bytes = i64::try_from(group.size).unwrap_or(i64::MAX);
            out.push(Node {
                id: file.path.clone(),
                label: name.unwrap_or_else(|| file.path.clone()),
                node_type: COPY_TYPE.to_owned(),
                values: vec![
                    Value::Text(label.clone()),
                    Value::Number(bytes),
                    Value::Number(file.modified),
                    Value::Text(file.path.clone()),
                ],
                ..Node::default()
            });
        }
    }
    out
}

/// What the level says about itself: the status bar text.
pub fn describe(shared: &Shared, saved: Option<&Saved>) -> Description {
    let Some(saved) = saved else {
        let status = shared.text("No search yet: “Find duplicates” is in the command bar and the context menu.", &[]);
        return Description { status, ..Description::default() };
    };
    let groups = saved.groups.iter().filter(|g| g.listed()).count();
    let status = if groups == 0 {
        shared.count(saved.files, "No duplicates left among 1 file", "No duplicates left among {} files", &[])
    } else {
        let groups = shared.count(groups, "1 group of duplicates", "{} groups of duplicates", &[]);
        let freed = shared.size(saved.wasted());
        shared.text("{} · {} can be freed · Edit → Select duplicates … picks the copies to delete", &[&groups, &freed])
    };
    Description { status, ..Description::default() }
}

/// The result changed: lists showing the level read it again, and its status follows.
pub fn changed(shared: &Shared) {
    let folder = shared.folder();
    let description = describe(shared, shared.saved().as_ref());
    let _ = shared.host.description_changed(&folder, &description);
    let _ = shared.host.refresh(Some(&folder));
}

/// Looks at the files of the result on a thread of its own – a large result or a volume that does not answer
/// takes longer than a call of filemar may – without holding the result meanwhile. Only when that changed what
/// the level lists is it listed again (which asks for this once more, and ends there). One look at a time.
pub fn check_later(shared: &Arc<Shared>) {
    if shared.checking.swap(true, Ordering::AcqRel) {
        return;
    }
    let s = shared.clone();
    let spawned = std::thread::Builder::new().name("dupes-check".into()).spawn(move || {
        let files = s.saved().as_ref().map(Saved::files).unwrap_or_default();
        let mut seen = HashMap::with_capacity(files.len());
        for (size, file) in files {
            if s.stop.load(Ordering::Relaxed) {
                break;
            }
            seen.insert(file.path.clone(), look(size, &file));
        }
        let stopped = s.stop.load(Ordering::Relaxed);
        let mut guard = s.saved();
        let changed = match guard.as_mut() {
            Some(saved) if !stopped => {
                let changed = saved.apply(&seen);
                if changed {
                    s.store(saved);
                }
                changed
            }
            _ => false,
        };
        drop(guard);
        s.checking.store(false, Ordering::Release);
        if changed {
            self::changed(&s);
        }
    });
    // The plugin joins it before it unloads (the host is gone after that).
    match spawned {
        Ok(thread) => {
            let finished = shared.checker().replace(thread);
            if let Some(finished) = finished {
                let _ = finished.join();
            }
        }
        Err(_) => shared.checking.store(false, Ordering::Release),
    }
}
