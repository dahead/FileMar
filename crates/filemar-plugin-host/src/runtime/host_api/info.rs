//! Information for a plugin: lists, windows, the clipboard and filemar's commands are asked of filemar (blocking,
//! see [`super::HostContext::query`]); the theme is kept by the host.

use super::{context, list_ref, lock, status};
use crate::protocol::{Clipboard, CommandInfo, ListInfo, Query, Reply, WindowInfo};
use filemar_plugin_api::abi::{
    FmClipboard, FmClipboardSink, FmCommandInfo, FmCommandsSink, FmItem, FmListInfo, FmListRef, FmListSink, FmStatus,
    FmStr, FmStrList, FmTabInfo, FmTheme, FmWindowInfo, FmWindowsSink, Growable,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn get_list(
    host: *mut c_void,
    list: *const FmListRef,
    user: *mut c_void,
    sink: FmListSink,
) -> FmStatus {
    // SAFETY: our pointer and a reference valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, list) = (context(host), list_ref(list)?);
            let Reply::List(list) = ctx.fetch(Query::List(list))? else { return Err(FmStatus::FAILED) };
            // SAFETY: the sink and user pointer of the plugin; the list lives for the call.
            hand_list(&list, user, sink);
            Ok(())
        })()
    })
}

/// # Safety
/// `sink` and `user` must be the plugin's, valid for the call.
unsafe fn hand_list(list: &ListInfo, user: *mut c_void, sink: FmListSink) {
    let items: Vec<FmItem> = list
        .items
        .iter()
        .map(|i| FmItem {
            size: size_of::<FmItem>(),
            name: FmStr::new(&i.name),
            path: FmStr::new(&i.path),
            group: FmStr::new(&i.group),
            bytes: i.size,
            modified: i.modified,
            created: i.created,
            flags: i.flags,
        })
        .collect();
    let raw = FmListInfo {
        size: size_of::<FmListInfo>(),
        window: FmStr::new(&list.window),
        tab: list.tab,
        pane: list.pane,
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
    let windows = match ctx.fetch(Query::Windows) {
        Ok(Reply::Windows(windows)) => windows,
        Ok(_) => return FmStatus::FAILED,
        Err(e) => return e,
    };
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
                    size: size_of::<FmTabInfo>(),
                    id: t.id,
                    title: FmStr::new(&t.title),
                    folder: FmStr::new(&t.folder),
                    group: FmStr::new(&t.group),
                    active: u32::from(t.active),
                    pinned: u32::from(t.pinned),
                    group_id: t.group_id,
                    view: t.view,
                    kind: t.kind,
                })
                .collect()
        })
        .collect();
    let raw: Vec<FmWindowInfo> = windows
        .iter()
        .zip(&tabs)
        .map(|(w, tabs)| FmWindowInfo {
            size: size_of::<FmWindowInfo>(),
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
    // SAFETY: `out` is writable for its `size` (ABI contract), which leads it.
    let size = unsafe { out.cast::<usize>().read_unaligned() };
    if size < FmTheme::MIN_SIZE {
        return FmStatus::INVALID_ARGUMENT;
    }
    // A plugin built for an older version gets only the fields it knows.
    let size = size.min(size_of::<FmTheme>());
    // SAFETY: our pointer (ABI contract).
    let t = *lock(&unsafe { context(host) }.theme);
    let theme = FmTheme {
        size,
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
    // SAFETY: `size` writable bytes at `out` (checked above, at most a whole `FmTheme`).
    unsafe { std::ptr::copy_nonoverlapping((&raw const theme).cast::<u8>(), out.cast::<u8>(), size) };
    FmStatus::OK
}

pub(super) unsafe extern "C" fn get_clipboard(host: *mut c_void, user: *mut c_void, sink: FmClipboardSink) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    let clipboard = match ctx.fetch(Query::Clipboard) {
        Ok(Reply::Clipboard(clipboard)) => clipboard,
        Ok(_) => return FmStatus::FAILED,
        Err(e) => return e,
    };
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

pub(super) unsafe extern "C" fn get_commands(host: *mut c_void, user: *mut c_void, sink: FmCommandsSink) -> FmStatus {
    // SAFETY: our pointer (ABI contract).
    let ctx = unsafe { context(host) };
    let commands = match ctx.fetch(Query::Commands) {
        Ok(Reply::Commands(commands)) => commands,
        Ok(_) => return FmStatus::FAILED,
        Err(e) => return e,
    };
    // SAFETY: the sink and user pointer of the plugin; everything lives for the call.
    unsafe { hand_commands(&commands, user, sink) };
    FmStatus::OK
}

/// # Safety
/// As [`hand_list`].
unsafe fn hand_commands(commands: &[CommandInfo], user: *mut c_void, sink: FmCommandsSink) {
    let raw: Vec<FmCommandInfo> = commands
        .iter()
        .map(|c| FmCommandInfo {
            size: size_of::<FmCommandInfo>(),
            id: FmStr::new(&c.id),
            title: FmStr::new(&c.title),
            shortcut: FmStr::new(&c.shortcut),
            enabled: u32::from(c.enabled),
        })
        .collect();
    // SAFETY: guaranteed by the caller.
    unsafe { sink(user, raw.as_ptr(), raw.len()) };
}
