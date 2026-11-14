//! API 0.5's general actions: filemar's commands, searching, Properties, Open with, terminals, favorites and the
//! preview. Running a command, typing into a terminal and favorites report filemar's outcome (blocking); the others
//! are sent as actions.

use super::{context, list_ref, list_ref_value, read, required, required_texts, status, text};
use crate::protocol::{Action, Query, Search};
use filemar_plugin_api::abi::{
    FAVORITE_FOLDER, FAVORITE_PINNED, FmListRef, FmSearch, FmStatus, FmStr, FmStrList, PREVIEW_PANE,
    PREVIEW_QUICK_LOOK, SEARCH_CONTENTS, TERMINAL_EXTERNAL, TERMINAL_TAB,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn run_command(host: *mut c_void, window: FmStr, id: FmStr) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let request = Query::RunCommand { window: text(window)?.to_owned(), id: required(id)?.to_owned() };
            context(host).ask(request).map(drop)
        })()
    })
}

pub(super) unsafe extern "C" fn start_search(host: *mut c_void, search: *const FmSearch) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, s) = (context(host), read(search)?);
            if s.scope > SEARCH_CONTENTS {
                return Err(FmStatus::UNSUPPORTED);
            }
            let search = Search {
                list: list_ref_value(s.list)?,
                folder: text(s.folder)?.to_owned(),
                query: text(s.query)?.to_owned(),
                scope: s.scope,
            };
            ctx.act(Action::StartSearch(search));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn show_properties(host: *mut c_void, paths: FmStrList) -> FmStatus {
    // SAFETY: our pointer and a borrowed list (ABI contract).
    status(unsafe {
        (|| {
            let paths = required_texts(paths)?;
            if paths.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            context(host).act(Action::ShowProperties(paths));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn open_with(host: *mut c_void, path: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe {
        (|| {
            // A real file, or a node that is a file to filemar (fetched first; filemar says when it is none).
            context(host).act(Action::OpenWith(required(path)?.to_owned()));
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn open_terminal(host: *mut c_void, folder: FmStr, place: u32) -> FmStatus {
    if !(TERMINAL_TAB..=TERMINAL_EXTERNAL).contains(&place) {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: as `open_with`.
    status(unsafe {
        (|| {
            context(host).act(Action::OpenTerminal { folder: text(folder)?.to_owned(), place });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn terminal_send(host: *mut c_void, list: *const FmListRef, text: FmStr) -> FmStatus {
    // SAFETY: our pointer, a reference and a string valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let request = Query::TerminalSend { list: list_ref(list)?, text: required(text)?.to_owned() };
            context(host).ask(request).map(drop)
        })()
    })
}

pub(super) unsafe extern "C" fn set_favorite(host: *mut c_void, path: FmStr, kind: u32, on: u32) -> FmStatus {
    if !(FAVORITE_FOLDER..=FAVORITE_PINNED).contains(&kind) || on > 1 {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: as `open_with`.
    status(unsafe {
        (|| {
            // A node (API 0.9) is a favorite of its own, never a pinned folder.
            let path = required(path)?;
            let node = filemar_core::virtual_folder::vfs_level(std::path::Path::new(path)).is_some();
            if node && kind == FAVORITE_PINNED {
                return Err(FmStatus::UNSUPPORTED);
            }
            let path = path.to_owned();
            context(host).ask(Query::Favorite { path, kind, on: on == 1 }).map(drop)
        })()
    })
}

pub(super) unsafe extern "C" fn show_preview(host: *mut c_void, path: FmStr, place: u32) -> FmStatus {
    if place != PREVIEW_QUICK_LOOK && place != PREVIEW_PANE {
        return FmStatus::UNSUPPORTED;
    }
    // SAFETY: as `open_with`.
    status(unsafe {
        (|| {
            let path = required(path)?.to_owned();
            context(host).act(Action::ShowPreview { path, place });
            Ok(())
        })()
    })
}
