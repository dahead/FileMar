//! The functions API 0.5 added to `FmHostApi` that filemar does not answer yet: they report `UNSUPPORTED` until
//! work package 4 of `docs/plugin-api-0.5-plan.md` adds their messages, and `select` until package 6 makes it real.

use filemar_plugin_api::abi::{
    FmCommandsSink, FmListRef, FmSearch, FmSelect, FmSelectionsSink, FmStatus, FmStr, FmStrList, FmTabAction,
    FmTrashSink,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn select(_: *mut c_void, _: *const FmSelect, _: *mut u64) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn get_selection(
    _: *mut c_void,
    _: *const FmListRef,
    _: *mut c_void,
    _: FmSelectionsSink,
) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn get_selections(_: *mut c_void, _: *mut c_void, _: FmSelectionsSink) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn get_commands(_: *mut c_void, _: *mut c_void, _: FmCommandsSink) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn get_trash(_: *mut c_void, _: *mut c_void, _: FmTrashSink) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn cancel_operation(_: *mut c_void, _: u64) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn undo_redo(_: *mut c_void, _: FmStr) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn tab_action(_: *mut c_void, _: *const FmTabAction, status: *mut FmStatus) -> u64 {
    if !status.is_null() {
        // SAFETY: a writable status of the plugin's (ABI contract).
        unsafe { status.write(FmStatus::UNSUPPORTED) };
    }
    0
}

pub(super) unsafe extern "C" fn window_action(_: *mut c_void, _: FmStr, _: u32) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn run_command(_: *mut c_void, _: FmStr, _: FmStr) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn start_search(_: *mut c_void, _: *const FmSearch) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn show_properties(_: *mut c_void, _: FmStrList) -> FmStatus {
    FmStatus::UNSUPPORTED
}

/// `open_with`.
pub(super) unsafe extern "C" fn path_only(_: *mut c_void, _: FmStr) -> FmStatus {
    FmStatus::UNSUPPORTED
}

/// `open_terminal` and `show_preview`.
pub(super) unsafe extern "C" fn path_and_place(_: *mut c_void, _: FmStr, _: u32) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn terminal_send(_: *mut c_void, _: *const FmListRef, _: FmStr) -> FmStatus {
    FmStatus::UNSUPPORTED
}

pub(super) unsafe extern "C" fn set_favorite(_: *mut c_void, _: FmStr, _: u32, _: u32) -> FmStatus {
    FmStatus::UNSUPPORTED
}
