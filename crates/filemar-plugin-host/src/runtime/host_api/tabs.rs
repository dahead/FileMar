//! API 0.5's tab and window actions, answered by filemar with their real outcome (blocking, see
//! [`super::HostContext::query`]).

use super::{context, list_ref_value, read, text, write_out};
use crate::protocol::{Query, TabAction};
use filemar_plugin_api::abi::{
    FmStatus, FmStr, FmTabAction, SORT_DESCENDING, TAB_ACTIVATE, TAB_RENAME_GROUP, TAB_SET_FILTER, TAB_SET_SORT,
    TAB_SET_VIEW, TAB_TO_GROUP, VIEW_DETAILS, VIEW_LARGE_ICONS, WINDOW_CLOSE, WINDOW_FOCUS,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn tab_action(host: *mut c_void, action: *const FmTabAction, out: *mut FmStatus) -> u64 {
    // SAFETY: our pointer, a struct valid for the call and a writable status or null (ABI contract).
    unsafe {
        let result = (|| {
            let (ctx, a) = (context(host), read(action)?);
            let request = TabAction {
                list: list_ref_value(a.list)?,
                kind: a.kind,
                group: a.group,
                text: text(a.text)?.to_owned(),
                value: a.value,
            };
            check(&request)?;
            ctx.ask(Query::TabAction(request))
        })();
        write_out(out, result.err().unwrap_or(FmStatus::OK));
        result.unwrap_or(0)
    }
}

/// Whether `action` is complete for its kind; `UNSUPPORTED` for unknown kinds and values.
fn check(action: &TabAction) -> Result<(), FmStatus> {
    if !(TAB_ACTIVATE..=TAB_SET_FILTER).contains(&action.kind) {
        return Err(FmStatus::UNSUPPORTED);
    }
    let valid = match action.kind {
        TAB_TO_GROUP | TAB_RENAME_GROUP => action.group != 0,
        TAB_SET_VIEW => {
            if !(VIEW_DETAILS..=VIEW_LARGE_ICONS).contains(&action.value) {
                return Err(FmStatus::UNSUPPORTED);
            }
            true
        }
        TAB_SET_SORT => {
            if action.value > SORT_DESCENDING {
                return Err(FmStatus::UNSUPPORTED);
            }
            !action.text.is_empty()
        }
        _ => true,
    };
    if valid { Ok(()) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

pub(super) unsafe extern "C" fn window_action(host: *mut c_void, window: FmStr, kind: u32) -> FmStatus {
    if kind != WINDOW_FOCUS && kind != WINDOW_CLOSE {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: our pointer and a borrowed string (ABI contract).
    super::status(unsafe {
        (|| context(host).ask(Query::WindowAction { window: text(window)?.to_owned(), kind }).map(drop))()
    })
}
