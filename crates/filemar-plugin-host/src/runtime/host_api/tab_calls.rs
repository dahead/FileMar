//! API 0.9's actions on tabs and lists: one call per purpose, answered by filemar with the real outcome
//! (blocking, see [`super::HostContext::query`]).

use super::{context, list_ref, status, text, write_out};
use crate::protocol::kinds::{
    TAB_ACTIVATE, TAB_CLOSE, TAB_NEW_GROUP, TAB_PIN, TAB_RENAME_GROUP, TAB_SET_FILTER, TAB_SET_GROUP_BY, TAB_SET_SORT,
    TAB_SET_VIEW, TAB_TO_GROUP, TAB_UNGROUP, TAB_UNPIN,
};
use crate::protocol::{ListRef, Query, TabAction};
use filemar_plugin_api::abi::{FmListRef, FmStatus, FmStr, SORT_DESCENDING, VIEW_DETAILS, VIEW_LARGE_ICONS};
use std::ffi::c_void;

/// What one call changes, besides the tab or list it names.
#[derive(Default)]
struct Change<'a> {
    group: u64,
    text: &'a str,
    value: u32,
}

/// Asks filemar for the action `kind` on `list`; the value of its answer (a new group's id).
///
/// # Safety
/// `host` must be the plugin's context and `list` null or valid for the call.
unsafe fn act(host: *mut c_void, list: *const FmListRef, kind: u32, change: Change<'_>) -> Result<u64, FmStatus> {
    // SAFETY: guaranteed by the caller.
    let (ctx, list) = unsafe { (context(host), list_ref(list)?) };
    let Change { group, text, value } = change;
    ctx.ask(Query::TabAction(TabAction { list, kind, group, text: text.to_owned(), value }))
}

pub(super) unsafe extern "C" fn tab_activate(host: *mut c_void, tab: *const FmListRef) -> FmStatus {
    // SAFETY: our pointer and a reference valid for the call (ABI contract).
    status(unsafe { act(host, tab, TAB_ACTIVATE, Change::default()) }.map(drop))
}

pub(super) unsafe extern "C" fn tab_close(host: *mut c_void, tab: *const FmListRef) -> FmStatus {
    // SAFETY: as `tab_activate`.
    status(unsafe { act(host, tab, TAB_CLOSE, Change::default()) }.map(drop))
}

pub(super) unsafe extern "C" fn tab_pin(host: *mut c_void, tab: *const FmListRef, pinned: u32) -> FmStatus {
    let kind = if pinned == 0 { TAB_UNPIN } else { TAB_PIN };
    // SAFETY: as `tab_activate`.
    status(unsafe { act(host, tab, kind, Change::default()) }.map(drop))
}

pub(super) unsafe extern "C" fn tab_group(host: *mut c_void, tab: *const FmListRef, group: u64) -> FmStatus {
    let kind = if group == 0 { TAB_UNGROUP } else { TAB_TO_GROUP };
    // SAFETY: as `tab_activate`.
    status(unsafe { act(host, tab, kind, Change { group, ..Change::default() }) }.map(drop))
}

pub(super) unsafe extern "C" fn tab_group_new(
    host: *mut c_void,
    tab: *const FmListRef,
    name: FmStr,
    group: *mut u64,
) -> FmStatus {
    // SAFETY: our pointer, a reference and a string valid for the call, and a writable id or null (ABI contract).
    status(unsafe {
        (|| {
            let id = act(host, tab, TAB_NEW_GROUP, Change { text: text(name)?, ..Change::default() })?;
            write_out(group, id);
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn group_rename(host: *mut c_void, window: FmStr, group: u64, name: FmStr) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, window, name) = (context(host), text(window)?, text(name)?);
            if group == 0 {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let list = ListRef { window: window.to_owned(), ..ListRef::default() };
            let action = TabAction { list, kind: TAB_RENAME_GROUP, group, text: name.to_owned(), value: 0 };
            ctx.ask(Query::TabAction(action)).map(drop)
        })()
    })
}

pub(super) unsafe extern "C" fn list_set_view(host: *mut c_void, list: *const FmListRef, view: u32) -> FmStatus {
    if !(VIEW_DETAILS..=VIEW_LARGE_ICONS).contains(&view) {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: as `tab_activate`.
    status(unsafe { act(host, list, TAB_SET_VIEW, Change { value: view, ..Change::default() }) }.map(drop))
}

pub(super) unsafe extern "C" fn list_set_sort(
    host: *mut c_void,
    list: *const FmListRef,
    by: FmStr,
    order: u32,
) -> FmStatus {
    if order > SORT_DESCENDING {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: our pointer, a reference and a string valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let by = text(by)?;
            if by.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            act(host, list, TAB_SET_SORT, Change { text: by, value: order, ..Change::default() }).map(drop)
        })()
    })
}

pub(super) unsafe extern "C" fn list_set_grouping(host: *mut c_void, list: *const FmListRef, by: FmStr) -> FmStatus {
    // SAFETY: as `list_set_sort`.
    status(unsafe {
        (|| act(host, list, TAB_SET_GROUP_BY, Change { text: text(by)?, ..Change::default() }).map(drop))()
    })
}

pub(super) unsafe extern "C" fn list_set_filter(host: *mut c_void, list: *const FmListRef, filter: FmStr) -> FmStatus {
    // SAFETY: as `list_set_sort`.
    status(unsafe {
        (|| act(host, list, TAB_SET_FILTER, Change { text: text(filter)?, ..Change::default() }).map(drop))()
    })
}
