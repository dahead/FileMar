//! API 0.5's file operations: starting every `OP_*` kind (checked here, run by filemar's engine; the result comes as
//! events), the trash's items, cancel, undo and redo.

use super::{context, list_ref_value, read, required_texts, status, text, texts};
use crate::protocol::{Action, Attributes, FileOperation, Query, Reply, TrashItem};
use filemar_plugin_api::abi::{
    ARCHIVE_LEVEL_DEFAULT, ARCHIVE_TAR_ZST, ARCHIVE_ZIP, ATTR_ALL, CONFLICT_KEEP_BOTH, FmFileOperation, FmStatus,
    FmStr, FmTrashItem, FmTrashSink, OP_COMPRESS, OP_COPY, OP_COPY_AS, OP_DELETE, OP_EMPTY_TRASH, OP_EXTRACT, OP_LINK,
    OP_MOVE, OP_NEW_FILE, OP_NEW_FOLDER, OP_RENAME, OP_RENAME_MANY, OP_RESTORE, OP_SET_ATTRIBUTES, OP_SYMLINK,
    OP_TRASH, OPF_ALL,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn file_operation(host: *mut c_void, operation: *const FmFileOperation) -> u64 {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    unsafe {
        (|| {
            let (ctx, o) = (context(host), read(operation)?);
            let mut op = FileOperation {
                id: 0,
                kind: o.kind,
                sources: if o.kind == OP_EMPTY_TRASH { texts(o.sources)? } else { required_texts(o.sources)? },
                target: text(o.target)?.to_owned(),
                targets: texts(o.targets)?,
                conflict: o.conflict,
                flags: o.flags,
                list: list_ref_value(o.list)?,
                format: o.format,
                level: o.level,
                attributes: Attributes {
                    set: o.attributes.set,
                    clear: o.attributes.clear,
                    modified: o.attributes.modified,
                    accessed: o.attributes.accessed,
                    created: o.attributes.created,
                },
            };
            check(&op)?;
            op.id = ctx.shared.new_id();
            let id = op.id;
            send(ctx, op)?;
            Ok::<_, FmStatus>(id)
        })()
    }
    .unwrap_or(0)
}

/// Hands the checked operation to filemar; `UNSUPPORTED` when it names a node: file operations act on real
/// files only until the part of API 0.9 that carries them to nodes is there.
pub(super) fn send(ctx: &super::HostContext, op: FileOperation) -> Result<(), FmStatus> {
    for path in op.sources.iter().chain(&op.targets).chain([&op.target]) {
        super::args::real(path)?;
    }
    ctx.act(Action::FileOperation(op));
    Ok(())
}

/// Whether `op` is complete for its kind (see the `OP_*` docs); `UNSUPPORTED` for unknown kinds and flags.
pub(super) fn check(op: &FileOperation) -> Result<(), FmStatus> {
    if op.conflict > CONFLICT_KEEP_BOTH || op.flags & !OPF_ALL != 0 {
        return Err(FmStatus::UNSUPPORTED);
    }
    let name = |s: &str| !s.is_empty() && !s.contains(['/', '\\']);
    let (sources, target) = (op.sources.len(), !op.target.is_empty());
    let pairs = sources > 0 && op.targets.len() == sources && op.targets.iter().all(|t| !t.is_empty());
    let names = op.targets.is_empty() || (op.targets.len() == sources && op.targets.iter().all(|t| name(t)));
    let valid = match op.kind {
        OP_COPY | OP_MOVE | OP_EXTRACT => sources > 0 && target,
        OP_TRASH | OP_DELETE | OP_RESTORE => sources > 0,
        OP_RENAME => sources == 1 && name(&op.target),
        OP_COPY_AS | OP_RENAME_MANY => pairs,
        OP_COMPRESS => {
            if !(ARCHIVE_ZIP..=ARCHIVE_TAR_ZST).contains(&op.format)
                || (op.level > 9 && op.level != ARCHIVE_LEVEL_DEFAULT)
            {
                return Err(FmStatus::UNSUPPORTED);
            }
            sources > 0 && target
        }
        OP_NEW_FOLDER | OP_NEW_FILE => target,
        OP_LINK | OP_SYMLINK => sources > 0 && target && names,
        OP_EMPTY_TRASH => sources == 0,
        OP_SET_ATTRIBUTES => {
            let a = op.attributes;
            if (a.set | a.clear) & !ATTR_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            sources > 0 && a.set & a.clear == 0
        }
        _ => return Err(FmStatus::UNSUPPORTED),
    };
    if valid { Ok(()) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

pub(super) unsafe extern "C" fn get_trash(host: *mut c_void, user: *mut c_void, sink: FmTrashSink) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    status(unsafe {
        (|| {
            let Reply::Trash(items) = context(host).fetch(Query::Trash)? else { return Err(FmStatus::FAILED) };
            // SAFETY: the sink and user pointer of the plugin; everything lives for the call.
            hand_trash(&items, user, sink);
            Ok(())
        })()
    })
}

/// # Safety
/// `sink` and `user` must be the plugin's, valid for the call.
unsafe fn hand_trash(items: &[TrashItem], user: *mut c_void, sink: FmTrashSink) {
    let raw: Vec<FmTrashItem> = items
        .iter()
        .map(|i| FmTrashItem {
            size: size_of::<FmTrashItem>(),
            id: FmStr::new(&i.id),
            original_path: FmStr::new(&i.original_path),
            deleted: i.deleted,
            bytes: i.size,
            directory: u32::from(i.directory),
        })
        .collect();
    // SAFETY: guaranteed by the caller; everything lives until the sink returns.
    unsafe { sink(user, raw.as_ptr(), raw.len()) };
}

pub(super) unsafe extern "C" fn cancel_operation(host: *mut c_void, id: u64) -> FmStatus {
    if id == 0 {
        return FmStatus::INVALID_ARGUMENT;
    }
    // SAFETY: our pointer (ABI contract).
    status(unsafe { context(host) }.ask(Query::CancelOperation(id)).map(drop))
}

pub(super) unsafe extern "C" fn undo(host: *mut c_void, window: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe { (|| context(host).ask(Query::Undo(text(window)?.to_owned())).map(drop))() })
}

pub(super) unsafe extern "C" fn redo(host: *mut c_void, window: FmStr) -> FmStatus {
    // SAFETY: as `undo`.
    status(unsafe { (|| context(host).ask(Query::Redo(text(window)?.to_owned())).map(drop))() })
}
