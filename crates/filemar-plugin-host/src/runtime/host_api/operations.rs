//! API 0.9's file operations: one function per operation, each with its own struct and the options all share.
//! Each is checked here, run by filemar's engine and a job of the plugin (`job_start`).

use super::job_start::Started;
use super::ops::{check, send};
use super::{HostContext, context, list_ref_value, read, required_texts, status, text, texts, write_out};
use crate::protocol::kinds::{
    OP_COMPRESS, OP_COPY, OP_COPY_AS, OP_DELETE, OP_EMPTY_TRASH, OP_EXTRACT, OP_LINK, OP_MOVE, OP_NEW_FILE,
    OP_NEW_FOLDER, OP_RENAME_MANY, OP_RESTORE, OP_SET_ATTRIBUTES, OP_SYMLINK, OP_TRASH,
};
use crate::protocol::{Attributes, FileOperation};
use filemar_plugin_api::abi::{
    CONFLICT_ASK, FmCompress, FmCopyAs, FmCreate, FmExtract, FmLink, FmListRef, FmOperationOptions, FmRemove, FmRename,
    FmRestore, FmSetAttributes, FmStatus, FmTransfer,
};
use std::ffi::c_void;

/// Starts the operation `make` reads from the plugin's struct, with `options` (null: the defaults), and writes
/// the number of its job to `job`.
///
/// # Safety
/// `host` must be the plugin's context, `options` null or valid for the call and `job` null or writable.
unsafe fn start(
    host: *mut c_void,
    options: *const FmOperationOptions,
    job: *mut u64,
    make: impl FnOnce() -> Result<FileOperation, FmStatus>,
) -> FmStatus {
    // SAFETY: guaranteed by the caller; `size` is checked by `read`.
    status(unsafe {
        (|| {
            let ctx: &HostContext = context(host);
            let mut op = make()?;
            let options = if options.is_null() {
                FmOperationOptions { size: 0, conflict: CONFLICT_ASK, flags: 0, list: FmListRef::ACTIVE }
            } else {
                read(options)?
            };
            (op.conflict, op.flags, op.list) = (options.conflict, options.flags, list_ref_value(options.list)?);
            check(&op)?;
            op.id = ctx.start(Started::Operation);
            let id = op.id;
            send(ctx, op)?;
            write_out(job, id);
            Ok(())
        })()
    })
}

/// An operation of `kind` on `sources` with `target`.
fn operation(kind: u32, sources: Vec<String>, target: &str) -> FileOperation {
    let keep = filemar_plugin_api::abi::FmAttributes::KEEP;
    let attributes =
        Attributes { set: 0, clear: 0, modified: keep.modified, accessed: keep.accessed, created: keep.created };
    FileOperation { kind, sources, target: target.to_owned(), attributes, ..FileOperation::default() }
}

macro_rules! operations {
    ($($(#[$doc:meta])* $name:ident($raw:ident: $t:ty) => $make:expr;)*) => {$(
        $(#[$doc])*
        pub(super) unsafe extern "C" fn $name(
            host: *mut c_void,
            operation: *const $t,
            options: *const FmOperationOptions,
            job: *mut u64,
        ) -> FmStatus {
            // SAFETY: our pointer and structs valid for the call (ABI contract); `size` is checked by `read`.
            unsafe {
                start(host, options, job, || {
                    let $raw = read(operation)?;
                    $make
                })
            }
        }
    )*};
}

/// # Safety
/// The struct's lists and strings must be valid for the call.
unsafe fn transfer(kind: u32, t: &FmTransfer) -> Result<FileOperation, FmStatus> {
    // SAFETY: forwarded.
    Ok(operation(kind, unsafe { required_texts(t.sources) }?, unsafe { text(t.folder) }?))
}

/// # Safety
/// As [`transfer`].
unsafe fn remove(kind: u32, r: &FmRemove) -> Result<FileOperation, FmStatus> {
    // SAFETY: forwarded.
    Ok(operation(kind, unsafe { required_texts(r.sources) }?, ""))
}

/// # Safety
/// As [`transfer`].
unsafe fn create(kind: u32, c: &FmCreate) -> Result<FileOperation, FmStatus> {
    // SAFETY: forwarded.
    Ok(operation(kind, Vec::new(), unsafe { text(c.path) }?))
}

/// # Safety
/// As [`transfer`].
unsafe fn link(kind: u32, l: &FmLink) -> Result<FileOperation, FmStatus> {
    // SAFETY: forwarded.
    unsafe {
        let op = operation(kind, required_texts(l.sources)?, text(l.folder)?);
        Ok(FileOperation { targets: texts(l.names)?, ..op })
    }
}

operations! {
    op_copy(t: FmTransfer) => transfer(OP_COPY, &t);
    op_move(t: FmTransfer) => transfer(OP_MOVE, &t);
    op_copy_as(c: FmCopyAs) => {
        let op = operation(OP_COPY_AS, required_texts(c.sources)?, "");
        Ok(FileOperation { targets: texts(c.targets)?, ..op })
    };
    op_rename(r: FmRename) => {
        let op = operation(OP_RENAME_MANY, required_texts(r.sources)?, "");
        Ok(FileOperation { targets: texts(r.names)?, ..op })
    };
    op_trash(r: FmRemove) => remove(OP_TRASH, &r);
    op_delete(r: FmRemove) => remove(OP_DELETE, &r);
    op_compress(c: FmCompress) => {
        let op = operation(OP_COMPRESS, required_texts(c.sources)?, text(c.archive)?);
        Ok(FileOperation { format: c.format, level: c.level, ..op })
    };
    op_extract(e: FmExtract) => Ok(operation(OP_EXTRACT, required_texts(e.archives)?, text(e.folder)?));
    op_new_folder(c: FmCreate) => create(OP_NEW_FOLDER, &c);
    op_new_file(c: FmCreate) => create(OP_NEW_FILE, &c);
    op_link(l: FmLink) => link(OP_LINK, &l);
    op_symlink(l: FmLink) => link(OP_SYMLINK, &l);
    op_restore(r: FmRestore) => Ok(operation(OP_RESTORE, required_texts(r.items)?, ""));
    op_set_attributes(s: FmSetAttributes) => {
        let a = s.attributes;
        let attributes =
            Attributes { set: a.set, clear: a.clear, modified: a.modified, accessed: a.accessed, created: a.created };
        Ok(FileOperation { attributes, ..operation(OP_SET_ATTRIBUTES, required_texts(s.sources)?, "") })
    };
}

pub(super) unsafe extern "C" fn op_empty_trash(
    host: *mut c_void,
    options: *const FmOperationOptions,
    job: *mut u64,
) -> FmStatus {
    // SAFETY: our pointer and options valid for the call (ABI contract).
    unsafe { start(host, options, job, || Ok(operation(OP_EMPTY_TRASH, Vec::new(), ""))) }
}
