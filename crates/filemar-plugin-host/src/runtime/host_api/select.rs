//! Selecting items of a list and reading the selection of one or every list, all answered by
//! filemar (blocking, see [`super::HostContext::query`]).

use super::{context, list_ref, list_ref_value, read, status, text, texts, write_out};
use crate::protocol::kinds::{SELECT_ALL, SELECT_INVERT, SELECT_NONE, SELECT_PATHS, SELECT_PATTERN};
use crate::protocol::{Query, Reply, Select, SelectionInfo};
use filemar_plugin_api::abi::{
    FmListRef, FmSelectItems, FmSelectPattern, FmSelectionInfo, FmSelectionsSink, FmStatus, FmStr, FmStrList,
    SELECT_REPLACE, SELECT_TOGGLE,
};
use std::ffi::c_void;

/// Asks filemar to select what `make` reads from the plugin's arguments and writes the number of matched items.
///
/// # Safety
/// `host` must be the plugin's context and `matched` null or writable.
unsafe fn ask(host: *mut c_void, matched: *mut u64, make: impl FnOnce() -> Result<Select, FmStatus>) -> FmStatus {
    // SAFETY: guaranteed by the caller.
    unsafe {
        write_out(matched, 0);
        status((|| {
            let request = make()?;
            if request.mode > SELECT_TOGGLE {
                return Err(FmStatus::UNSUPPORTED);
            }
            write_out(matched, context(host).ask(Query::Select(request))?);
            Ok(())
        })())
    }
}

pub(super) unsafe extern "C" fn select_items(
    host: *mut c_void,
    items: *const FmSelectItems,
    matched: *mut u64,
) -> FmStatus {
    // SAFETY: our pointer, a struct valid for the call and a writable count or null (ABI contract).
    unsafe {
        ask(host, matched, || {
            let s = read(items)?;
            Ok(Select {
                list: list_ref_value(s.list)?,
                folder: text(s.folder)?.to_owned(),
                mode: s.mode,
                what: SELECT_PATHS,
                paths: texts(s.paths)?,
                pattern: String::new(),
                focus: text(s.focus)?.to_owned(),
            })
        })
    }
}

pub(super) unsafe extern "C" fn select_pattern(
    host: *mut c_void,
    pattern: *const FmSelectPattern,
    matched: *mut u64,
) -> FmStatus {
    // SAFETY: as `select_items`.
    unsafe {
        ask(host, matched, || {
            let s = read(pattern)?;
            let pattern = text(s.pattern)?;
            if pattern.trim().is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            Ok(Select {
                list: list_ref_value(s.list)?,
                folder: text(s.folder)?.to_owned(),
                mode: s.mode,
                what: SELECT_PATTERN,
                pattern: pattern.to_owned(),
                ..Select::default()
            })
        })
    }
}

/// All, none or invert (`what`) in `list`.
///
/// # Safety
/// As [`ask`], with `list` null or valid for the call.
unsafe fn whole(host: *mut c_void, list: *const FmListRef, matched: *mut u64, what: u32) -> FmStatus {
    // SAFETY: forwarded.
    unsafe {
        ask(host, matched, || Ok(Select { list: list_ref(list)?, mode: SELECT_REPLACE, what, ..Select::default() }))
    }
}

pub(super) unsafe extern "C" fn select_all(host: *mut c_void, list: *const FmListRef, matched: *mut u64) -> FmStatus {
    // SAFETY: our pointer, a reference valid for the call and a writable count or null (ABI contract).
    unsafe { whole(host, list, matched, SELECT_ALL) }
}

pub(super) unsafe extern "C" fn select_none(host: *mut c_void, list: *const FmListRef) -> FmStatus {
    // SAFETY: as `select_all`.
    unsafe { whole(host, list, std::ptr::null_mut(), SELECT_NONE) }
}

pub(super) unsafe extern "C" fn select_invert(
    host: *mut c_void,
    list: *const FmListRef,
    matched: *mut u64,
) -> FmStatus {
    // SAFETY: as `select_all`.
    unsafe { whole(host, list, matched, SELECT_INVERT) }
}

pub(super) unsafe extern "C" fn get_selection(
    host: *mut c_void,
    list: *const FmListRef,
    user: *mut c_void,
    sink: FmSelectionsSink,
) -> FmStatus {
    // SAFETY: our pointer and a reference valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, list) = (context(host), list_ref(list)?);
            let Reply::Selections(selections) = ctx.fetch(Query::Selection(list))? else {
                return Err(FmStatus::FAILED);
            };
            if selections.len() != 1 {
                return Err(FmStatus::FAILED);
            }
            // SAFETY: the sink and user pointer of the plugin; everything lives for the call.
            hand_selections(&selections, user, sink);
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn get_selections(
    host: *mut c_void,
    user: *mut c_void,
    sink: FmSelectionsSink,
) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    status(unsafe {
        (|| {
            let Reply::Selections(selections) = context(host).fetch(Query::Selections)? else {
                return Err(FmStatus::FAILED);
            };
            // SAFETY: as in `get_selection`.
            hand_selections(&selections, user, sink);
            Ok(())
        })()
    })
}

/// # Safety
/// `sink` and `user` must be the plugin's, valid for the call.
unsafe fn hand_selections(selections: &[SelectionInfo], user: *mut c_void, sink: FmSelectionsSink) {
    let paths: Vec<Vec<FmStr>> = selections.iter().map(|s| s.paths.iter().map(|p| FmStr::new(p)).collect()).collect();
    let raw: Vec<FmSelectionInfo> = selections
        .iter()
        .zip(&paths)
        .map(|(s, paths)| FmSelectionInfo {
            size: size_of::<FmSelectionInfo>(),
            window: FmStr::new(&s.window),
            tab: s.tab,
            pane: s.pane,
            folder: FmStr::new(&s.folder),
            paths: FmStrList::new(paths),
            focused: FmStr::new(&s.focused),
            active: u32::from(s.active),
        })
        .collect();
    // SAFETY: guaranteed by the caller; everything lives until the sink returns.
    unsafe { sink(user, raw.as_ptr(), raw.len()) };
}
