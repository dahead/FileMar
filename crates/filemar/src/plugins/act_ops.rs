//! File operations a plugin asks for: copy, move, trash and delete through filemar's engine (with its panel,
//! conflict questions and undo), and renaming.

use super::targets::recent_window;
use crate::dialogs::confirm::Confirm;
use crate::ops::JobSpec;
use crate::shared::Shared;
use filemar_core::file_ops::{ConflictPolicy, OpKind};
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_plugin_api::abi::{
    OP_COPY, OP_DELETE, OP_MOVE, OP_RENAME, OP_TRASH, RESULT_CANCELLED, RESULT_FAILED, RESULT_OK,
};
use filemar_plugin_host::client::{Event, FileOperation};
use gpui::{App, AppContext as _};
use std::path::PathBuf;

/// Copy, move, trash or delete for `owner` (plugin id, its operation id), on the undo stack of window `origin`.
fn start(
    kind: OpKind,
    sources: Vec<PathBuf>,
    target: Option<PathBuf>,
    origin: &str,
    owner: (String, u64),
    cx: &mut App,
) {
    let spec = JobSpec::Transfer { kind, sources, target };
    crate::ops::start_job(spec, ConflictPolicy::Ask, origin, Some(owner), cx);
}

/// Tells `plugin` how its operation `id` ended.
fn operation_ended(plugin: &str, id: u64, result: u32, text: String, cx: &App) {
    Shared::get(cx).plugins.send_event(plugin, Event::Operation { id, result, text });
}

pub(super) fn file_operation(plugin: String, operation: FileOperation, cx: &mut App) {
    // Until work package 7 (`docs/plugin-api-0.5-plan.md`) only the kinds and options of API 0.4 run.
    let plain = FileOperation {
        id: operation.id,
        kind: operation.kind,
        sources: operation.sources.clone(),
        target: operation.target.clone(),
        ..FileOperation::default()
    };
    if operation != plain || !matches!(operation.kind, OP_COPY | OP_MOVE | OP_TRASH | OP_DELETE | OP_RENAME) {
        let text = "This version of filemar does not run this operation yet.".to_owned();
        operation_ended(&plugin, operation.id, RESULT_FAILED, text, cx);
        return;
    }
    let FileOperation { id, kind, sources, target, .. } = operation;
    let Some(handle) = recent_window(cx) else {
        operation_ended(&plugin, id, RESULT_CANCELLED, String::new(), cx);
        return;
    };
    let sources: Vec<PathBuf> = sources.into_iter().map(PathBuf::from).collect();
    let origin = handle.read_with(cx, |root, _| root.id.clone()).unwrap_or_default();
    let target_folder = Some(PathBuf::from(&target));
    match kind {
        OP_COPY => start(OpKind::Copy, sources, target_folder, &origin, (plugin, id), cx),
        OP_MOVE => start(OpKind::Move, sources, target_folder, &origin, (plugin, id), cx),
        OP_TRASH => start(OpKind::Trash, sources, None, &origin, (plugin, id), cx),
        OP_DELETE => {
            // Not undoable: the user decides.
            let name = Shared::get(cx).plugins.name(&plugin);
            let _ = handle.update(cx, move |root, window, cx| {
                let text = tf!(
                    "The plugin “{}” wants to delete {} items permanently. This cannot be undone.",
                    name,
                    sources.len()
                );
                let buttons = vec![t("Delete permanently").into(), t("Cancel").into()];
                let confirm = cx.new(|cx| Confirm::new(t("Delete permanently?"), text, buttons, cx));
                root.open_confirm(
                    confirm,
                    move |root, answer, _, cx| {
                        if answer == 0 {
                            let owner = (plugin.clone(), id);
                            start(OpKind::Delete, sources.clone(), None, &root.id, owner, cx);
                        } else {
                            operation_ended(&plugin, id, RESULT_CANCELLED, String::new(), cx);
                        }
                    },
                    window,
                    cx,
                );
            });
        }
        OP_RENAME => rename(plugin, id, sources.into_iter().next().unwrap_or_default(), target, handle, cx),
        _ => operation_ended(&plugin, id, RESULT_FAILED, String::new(), cx),
    }
}

/// Renames on a worker, then records the undo entry in the window and reads the folder again.
fn rename(
    plugin: String,
    id: u64,
    source: PathBuf,
    name: String,
    handle: gpui::WindowHandle<crate::app::Root>,
    cx: &mut App,
) {
    let (tx, rx) = futures::channel::oneshot::channel();
    crate::dialogs::spawn_worker("plugin rename", move || {
        let to = source.with_file_name(&name);
        let result = if to.symlink_metadata().is_ok() {
            Err(tf!("{} already exists", to.display()))
        } else {
            std::fs::rename(&source, &to).map_err(|e| format!("{}: {e}", source.display()))
        };
        let _ = tx.send((source, name, result));
    });
    cx.spawn(async move |cx| {
        let Ok((source, name, result)) = rx.await else { return };
        cx.update(|cx| {
            let folder = source.parent().map(PathBuf::from).unwrap_or_default();
            let (code, text) = match &result {
                Ok(()) => (RESULT_OK, String::new()),
                Err(e) => (RESULT_FAILED, e.clone()),
            };
            if result.is_ok() {
                let old = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let entry = filemar_core::undo::UndoEntry::Rename { folder: folder.clone(), pairs: vec![(old, name)] };
                let _ = handle.update(cx, |root, _, cx| {
                    root.record_undo(entry, cx);
                    root.plugin_refresh(&folder.to_string_lossy(), cx);
                });
            }
            operation_ended(&plugin, id, code, text, cx);
        });
    })
    .detach();
}
