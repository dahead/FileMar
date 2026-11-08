//! Information for a plugin: lists and windows and the clipboard are asked of filemar (blocking, see
//! [`super::HostContext::query`]); the theme is kept by the host.

use super::{context, lock};
use crate::protocol::{Clipboard, ListInfo, Query, Reply, WindowInfo};
use filemar_plugin_api::abi::{
    FmClipboard, FmClipboardSink, FmItem, FmListInfo, FmListSink, FmStatus, FmStr, FmStrList, FmTabInfo, FmTheme,
    FmWindowInfo, FmWindowsSink, LIST_SECOND,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn get_list(
    host: *mut c_void,
    which: u32,
    user: *mut c_void,
    sink: FmListSink,
) -> FmStatus {
    if which > LIST_SECOND {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    match ctx.query(Query::List(which)) {
        Some(Reply::List(list)) => {
            // SAFETY: the sink and user pointer of the plugin; the list lives for the call.
            unsafe { hand_list(&list, user, sink) };
            FmStatus::OK
        }
        _ => FmStatus::FAILED,
    }
}

/// # Safety
/// `sink` and `user` must be the plugin's, valid for the call.
unsafe fn hand_list(list: &ListInfo, user: *mut c_void, sink: FmListSink) {
    let items: Vec<FmItem> = list
        .items
        .iter()
        .map(|i| FmItem {
            name: FmStr::new(&i.name),
            size: i.size,
            modified: i.modified,
            created: i.created,
            flags: i.flags,
        })
        .collect();
    let raw = FmListInfo {
        size: size_of::<FmListInfo>(),
        window: FmStr::new(&list.window),
        tab: list.tab,
        folder: FmStr::new(&list.folder),
        items: items.as_ptr(),
        item_count: items.len(),
        selected: list.selected.as_ptr(),
        selected_count: list.selected.len(),
        focused: list.focused.map_or(-1, i64::from),
    };
    // SAFETY: guaranteed by the caller; `raw` and what it points to live until the sink returns.
    unsafe { sink(user, &raw) };
}

pub(super) unsafe extern "C" fn get_windows(host: *mut c_void, user: *mut c_void, sink: FmWindowsSink) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    let Some(Reply::Windows(windows)) = ctx.query(Query::Windows) else { return FmStatus::FAILED };
    // SAFETY: the sink and user pointer of the plugin; everything lives for the call.
    unsafe { hand_windows(&windows, user, sink) };
    FmStatus::OK
}

/// # Safety
/// As [`hand_list`].
unsafe fn hand_windows(windows: &[WindowInfo], user: *mut c_void, sink: FmWindowsSink) {
    let tabs: Vec<Vec<FmTabInfo>> = windows
        .iter()
        .map(|w| {
            w.tabs
                .iter()
                .map(|t| FmTabInfo {
                    id: t.id,
                    title: FmStr::new(&t.title),
                    folder: FmStr::new(&t.folder),
                    group: FmStr::new(&t.group),
                    active: u32::from(t.active),
                })
                .collect()
        })
        .collect();
    let raw: Vec<FmWindowInfo> = windows
        .iter()
        .zip(&tabs)
        .map(|(w, tabs)| FmWindowInfo {
            id: FmStr::new(&w.id),
            focused: u32::from(w.focused),
            tabs: tabs.as_ptr(),
            tab_count: tabs.len(),
            second_folder: FmStr::new(&w.second_folder),
        })
        .collect();
    // SAFETY: guaranteed by the caller; everything lives until the sink returns.
    unsafe { sink(user, raw.as_ptr(), raw.len()) };
}

pub(super) unsafe extern "C" fn get_theme(host: *mut c_void, out: *mut FmTheme) -> FmStatus {
    if out.is_null() {
        return FmStatus::INVALID_ARGUMENT;
    }
    // SAFETY: our pointer; `out` is writable for its `size` (ABI contract), checked to cover the struct.
    unsafe {
        if (*out).size < size_of::<FmTheme>() {
            return FmStatus::INVALID_ARGUMENT;
        }
        let t = *lock(&context(host).theme);
        *out = FmTheme {
            size: size_of::<FmTheme>(),
            dark: u32::from(t.dark),
            window: t.window,
            content: t.content,
            layer: t.layer,
            text: t.text,
            text_secondary: t.text_secondary,
            accent: t.accent,
            divider: t.divider,
            error: t.error,
            warning: t.warning,
            success: t.success,
        };
    }
    FmStatus::OK
}

pub(super) unsafe extern "C" fn get_clipboard(host: *mut c_void, user: *mut c_void, sink: FmClipboardSink) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    let Some(Reply::Clipboard(clipboard)) = ctx.query(Query::Clipboard) else { return FmStatus::FAILED };
    // SAFETY: the sink and user pointer of the plugin; everything lives for the call.
    unsafe { hand_clipboard(&clipboard, user, sink) };
    FmStatus::OK
}

/// # Safety
/// As [`hand_list`].
unsafe fn hand_clipboard(clipboard: &Clipboard, user: *mut c_void, sink: FmClipboardSink) {
    let files: Vec<FmStr> = clipboard.files.iter().map(|f| FmStr::new(f)).collect();
    let raw = FmClipboard {
        size: size_of::<FmClipboard>(),
        text: FmStr::new(&clipboard.text),
        files: FmStrList::new(&files),
        cut: u32::from(clipboard.cut),
    };
    // SAFETY: guaranteed by the caller.
    unsafe { sink(user, &raw) };
}
