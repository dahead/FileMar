//! File operations a plugin asks for (API 0.5): every `OP_*` kind runs as one of filemar's file operations with its
//! card (progress, cancel, conflicts after the plugin's policy, undo on the stack of the window its `list` names).
//! Permanent deletes and emptying the trash ask the user first. The host checked the arguments already.

use super::targets::window_of;
use crate::dialogs::confirm::Confirm;
use crate::ops::{JobSpec, PluginOwner};
use crate::shared::Shared;
use filemar_core::archive::ArchiveFormat;
use filemar_core::file_ops::attrs::{self, AttrChange};
use filemar_core::file_ops::links::LinkKind;
use filemar_core::file_ops::{ConflictPolicy, OpKind, Resolution};
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_plugin_api::abi::{
    ARCHIVE_LEVEL_DEFAULT, ARCHIVE_TAR, ARCHIVE_TAR_GZ, ARCHIVE_TAR_XZ, ARCHIVE_ZIP, ATTR_HIDDEN, ATTR_READONLY,
    ATTR_TIME_KEEP, CONFLICT_KEEP_BOTH, CONFLICT_REPLACE, CONFLICT_SKIP, OPF_SELECT, RESULT_CANCELLED, RESULT_FAILED,
};
use filemar_plugin_host::client::{Attributes, Event, FileOperation};
use filemar_plugin_host::protocol::kinds::{
    OP_COMPRESS, OP_COPY, OP_COPY_AS, OP_DELETE, OP_EMPTY_TRASH, OP_EXTRACT, OP_LINK, OP_MOVE, OP_NEW_FILE,
    OP_NEW_FOLDER, OP_RENAME, OP_RENAME_MANY, OP_RESTORE, OP_SET_ATTRIBUTES, OP_SYMLINK, OP_TRASH,
};
use gpui::{App, AppContext as _};
use std::path::PathBuf;

/// Tells `plugin` how its operation `id` ended.
fn operation_ended(plugin: &str, id: u64, result: u32, text: String, cx: &App) {
    Shared::get(cx).plugins.send_event(plugin, Event::JobEnded { job: id, result, errors: text });
}

pub(super) fn file_operation(plugin: String, op: FileOperation, cx: &mut App) {
    let Some(handle) = window_of(&op.list, cx) else {
        operation_ended(&plugin, op.id, RESULT_FAILED, t("There is no such window.").to_owned(), cx);
        return;
    };
    let origin = handle.read_with(cx, |root, _| root.id.clone()).unwrap_or_default();
    let select = (op.flags & OPF_SELECT != 0).then(|| op.list.clone());
    let owner = PluginOwner { plugin, id: op.id, select };
    let conflict = policy(op.conflict);
    let Some(spec) = spec(op, cx) else {
        let text = t("This version of filemar does not run this operation.").to_owned();
        operation_ended(&owner.plugin, owner.id, RESULT_FAILED, text, cx);
        return;
    };
    match spec {
        JobSpec::Transfer { kind: OpKind::Delete, ref sources, .. } => {
            let name = Shared::get(cx).plugins.name(&owner.plugin);
            let title = t("Delete permanently?").to_owned();
            let text = tf!(
                "The plugin “{}” wants to delete {} items permanently. This cannot be undone.",
                name,
                sources.len()
            );
            confirm(handle, (title, text, t("Delete permanently").to_owned()), spec, owner, cx);
        }
        JobSpec::EmptyTrash => {
            let name = Shared::get(cx).plugins.name(&owner.plugin);
            let trash = t(Shared::get(cx).platform.capabilities().trash_name);
            let text = tf!("The plugin “{}” wants to empty the {}. This cannot be undone.", name, trash);
            confirm(handle, (tf!("Empty the {}?", trash), text, tf!("Empty the {}", trash)), spec, owner, cx);
        }
        spec => crate::ops::start_job(spec, conflict, &origin, Some(owner), cx),
    }
}

fn policy(conflict: u32) -> ConflictPolicy {
    match conflict {
        CONFLICT_SKIP => ConflictPolicy::Fixed(Resolution::Skip),
        CONFLICT_REPLACE => ConflictPolicy::Fixed(Resolution::Replace),
        CONFLICT_KEEP_BOTH => ConflictPolicy::Fixed(Resolution::KeepBoth),
        _ => ConflictPolicy::Ask,
    }
}

/// The panel's job for `op`; `None` for a kind or format this filemar does not know.
fn spec(op: FileOperation, cx: &App) -> Option<JobSpec> {
    let FileOperation { kind, sources, target, targets, format, level, attributes, .. } = op;
    let paths = |v: Vec<String>| v.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    let pairs = |sources: Vec<String>, targets: Vec<String>| {
        sources.into_iter().map(PathBuf::from).zip(targets.into_iter().map(PathBuf::from)).collect()
    };
    let transfer = |kind, target: Option<String>| JobSpec::Transfer {
        kind,
        sources: paths(sources.clone()),
        target: target.map(PathBuf::from),
    };
    Some(match kind {
        OP_COPY => transfer(OpKind::Copy, Some(target)),
        OP_MOVE => transfer(OpKind::Move, Some(target)),
        OP_TRASH => transfer(OpKind::Trash, None),
        OP_DELETE => transfer(OpKind::Delete, None),
        OP_RENAME => {
            let source = PathBuf::from(sources.into_iter().next()?);
            let to = source.with_file_name(&target);
            JobSpec::RenameMany { pairs: vec![(source, to)] }
        }
        OP_COPY_AS => JobSpec::CopyAs { pairs: pairs(sources, targets) },
        OP_RENAME_MANY => JobSpec::RenameMany { pairs: pairs(sources, targets) },
        OP_COMPRESS => {
            let format = match format {
                ARCHIVE_ZIP => ArchiveFormat::Zip,
                ARCHIVE_TAR => ArchiveFormat::Tar,
                ARCHIVE_TAR_GZ => ArchiveFormat::TarGz,
                ARCHIVE_TAR_XZ => ArchiveFormat::TarXz,
                _ => ArchiveFormat::TarZst,
            };
            let level = (level != ARCHIVE_LEVEL_DEFAULT).then_some(level);
            JobSpec::Compress { sources: paths(sources), target: target.into(), format, level }
        }
        OP_EXTRACT => JobSpec::Extract { archives: paths(sources), target: Some(target.into()) },
        OP_NEW_FOLDER | OP_NEW_FILE => JobSpec::NewItem { path: target.into(), folder: kind == OP_NEW_FOLDER },
        OP_LINK | OP_SYMLINK => {
            // Where links are shortcuts, their names end in `.lnk` like the user's own.
            let shell = kind == OP_LINK && Shared::get(cx).platform.capabilities().shell_links;
            let sources = paths(sources);
            let names = if shell { shortcut_names(&sources, targets) } else { targets };
            JobSpec::Links { sources, target: target.into(), names, kind: LinkKind::Symbolic, shell }
        }
        OP_RESTORE => JobSpec::Restore { ids: sources },
        OP_EMPTY_TRASH => JobSpec::EmptyTrash,
        OP_SET_ATTRIBUTES => JobSpec::Attributes { paths: paths(sources), change: change(attributes) },
        _ => return None,
    })
}

/// `name.lnk` for a given name, else "name - Shortcut.lnk" as "Create shortcut" names them.
fn shortcut_names(sources: &[PathBuf], names: Vec<String>) -> Vec<String> {
    let lnk = |n: String| if n.to_lowercase().ends_with(".lnk") { n } else { format!("{n}.lnk") };
    if !names.is_empty() {
        return names.into_iter().map(lnk).collect();
    }
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    sources.iter().map(|s| tf!("{} - Shortcut.lnk", name(s))).collect()
}

fn change(a: Attributes) -> AttrChange {
    let flags = |f: u32| {
        (if f & ATTR_READONLY != 0 { attrs::READONLY } else { 0 })
            | (if f & ATTR_HIDDEN != 0 { attrs::HIDDEN } else { 0 })
    };
    let time = |t: i64| (t != ATTR_TIME_KEEP).then_some(t);
    AttrChange {
        set: flags(a.set),
        clear: flags(a.clear),
        modified: time(a.modified),
        accessed: time(a.accessed),
        created: time(a.created),
    }
}

/// Asks the user (title, text, the confirming button) before `spec` runs; "Cancel" ends it as cancelled.
fn confirm(
    handle: gpui::WindowHandle<crate::app::Root>,
    (title, text, button): (String, String, String),
    spec: JobSpec,
    owner: PluginOwner,
    cx: &mut App,
) {
    let _ = handle.update(cx, move |root, window, cx| {
        let buttons = vec![button.into(), t("Cancel").into()];
        let confirm = cx.new(|cx| Confirm::new(title, text, buttons, cx));
        root.open_confirm(
            confirm,
            move |root, answer, _, cx| {
                if answer == 0 {
                    crate::ops::start_job(spec.clone(), ConflictPolicy::Ask, &root.id, Some(owner.clone()), cx);
                } else {
                    operation_ended(&owner.plugin, owner.id, RESULT_CANCELLED, String::new(), cx);
                }
            },
            window,
            cx,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_names_end_in_lnk() {
        let sources = [PathBuf::from("/a/b.txt")];
        assert_eq!(shortcut_names(&sources, Vec::new()), vec!["b.txt - Shortcut.lnk".to_owned()]);
        assert_eq!(shortcut_names(&sources, vec!["x".into()]), vec!["x.lnk".to_owned()]);
        assert_eq!(shortcut_names(&sources, vec!["y.LNK".into()]), vec!["y.LNK".to_owned()]);
    }

    #[test]
    fn kept_times_stay_and_flags_map() {
        let a =
            Attributes { set: ATTR_READONLY, clear: ATTR_HIDDEN, modified: 5, accessed: ATTR_TIME_KEEP, created: 0 };
        let c = change(a);
        assert_eq!((c.set, c.clear), (attrs::READONLY, attrs::HIDDEN));
        assert_eq!((c.modified, c.accessed, c.created), (Some(5), None, Some(0)));
    }
}
