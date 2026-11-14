//! [`Host`]'s information of API 0.3: lists, windows, the theme and the clipboard (reading and setting it).

use super::WindowInfo;
use super::{Clipboard, Error, Host, Item, ListInfo, ListRef, NodeListInfo, Pane, TabInfo, TabKind, Theme, View};
use super::{check, strs};
use crate::abi::{FmClipboard, FmListInfo, FmNodeListInfo, FmStatus, FmStr, FmStrList, FmWindowInfo, elements};
use std::ffi::c_void;

impl Host {
    /// The state of a list: folder, items, selection, focus. Blocks until filemar answered (a few milliseconds).
    pub fn list(&self, list: &ListRef<'_>) -> Result<ListInfo, Error> {
        let raw = list.raw();
        let mut out: Option<ListInfo> = None;
        // SAFETY: valid table; `raw` and `out` outlive the call, `out` is what `list_sink` writes to.
        check(unsafe { (self.api.get_list)(self.api.host, &raw, (&raw mut out).cast(), list_sink) })?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// The state of a list that shows nodes: the container, the nodes with their types and values, the selection
    /// and the focus. A list of files is [`crate::abi::FmStatus::UNSUPPORTED`] here – [`Host::list`] reads it –
    /// and a list of nodes there. Blocks like [`Host::list`].
    pub fn node_list(&self, list: &ListRef<'_>) -> Result<NodeListInfo, Error> {
        let raw = list.raw();
        let mut out: Option<NodeListInfo> = None;
        // SAFETY: valid table; `raw` and `out` outlive the call, `out` is what `node_list_sink` writes to.
        check(unsafe { (self.api.get_node_list)(self.api.host, &raw, (&raw mut out).cast(), node_list_sink) })?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// filemar's windows and their tabs. Blocks like [`Host::list`].
    pub fn windows(&self) -> Result<Vec<WindowInfo>, Error> {
        let mut out: Option<Vec<WindowInfo>> = None;
        // SAFETY: as `list`.
        check(unsafe { (self.api.get_windows)(self.api.host, (&raw mut out).cast(), windows_sink) })?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// The colors of filemar's theme. Does not block.
    pub fn theme(&self) -> Result<Theme, Error> {
        let mut theme = Theme { size: size_of::<Theme>(), ..Theme::default() };
        // SAFETY: valid table; `theme` is writable for its `size`.
        check(unsafe { (self.api.get_theme)(self.api.host, &mut theme) })?;
        Ok(theme)
    }

    /// The clipboard's text and files. Blocks like [`Host::list`].
    pub fn clipboard(&self) -> Result<Clipboard, Error> {
        let mut out: Option<Clipboard> = None;
        // SAFETY: as `list`.
        check(unsafe { (self.api.get_clipboard)(self.api.host, (&raw mut out).cast(), clipboard_sink) })?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// Puts text and / or files on the clipboard (`cut`: pasting the files moves them).
    pub fn set_clipboard(&self, text: Option<&str>, files: &[&str], cut: bool) -> Result<(), Error> {
        let files = strs(files);
        let raw = FmClipboard {
            size: size_of::<FmClipboard>(),
            text: FmStr::new(text.unwrap_or("")),
            files: FmStrList::new(&files),
            cut: u32::from(cut),
        };
        // SAFETY: valid table; `raw`, `files` and the strings live for the call.
        check(unsafe { (self.api.set_clipboard)(self.api.host, &raw) })
    }
}

/// Copies the state of a list of nodes into `*user` (an `Option<NodeListInfo>`).
unsafe extern "C" fn node_list_sink(user: *mut c_void, list: *const FmNodeListInfo) {
    // SAFETY: `user` is the caller's `Option<NodeListInfo>`; the host keeps the list valid for the call.
    unsafe {
        let Some(l) = crate::abi::read_struct(list) else { return };
        let Some(nodes) = elements(l.nodes, l.node_count) else { return };
        let Some(nodes) = nodes.map(|n| crate::Node::from_abi(&n)).collect::<Option<Vec<_>>>() else { return };
        let selected =
            if l.selected_count == 0 { &[][..] } else { std::slice::from_raw_parts(l.selected, l.selected_count) };
        *user.cast::<Option<NodeListInfo>>() = Some(NodeListInfo {
            window: owned(l.window),
            tab: l.tab,
            pane: Pane::from_raw(l.pane),
            container: owned(l.container),
            plugin: owned(l.plugin),
            fields: l.fields.as_slice().iter().map(|&f| owned(f)).collect(),
            nodes,
            selected: selected.iter().map(|&i| i as usize).collect(),
            focused: usize::try_from(l.focused).ok(),
        });
    }
}

/// # Safety
/// `s` must be valid for the call (host contract).
pub(super) unsafe fn owned(s: FmStr) -> String {
    // SAFETY: forwarded.
    unsafe { s.as_str() }.unwrap_or_default().to_owned()
}

/// # Safety
/// `ptr` must be null or point to `len` initialized values valid for the call.
unsafe fn slice<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if ptr.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: guaranteed by the caller.
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

unsafe extern "C" fn list_sink(user: *mut c_void, list: *const FmListInfo) {
    if list.is_null() {
        return;
    }
    // SAFETY: `user` is the `Option<ListInfo>` of `Host::list`; the host keeps `list` and everything it points to
    // valid for this call.
    unsafe {
        let l = *list;
        let Some(items) = elements(l.items, l.item_count) else { return };
        let items = items
            .map(|i| Item {
                name: owned(i.name),
                path: owned(i.path),
                group: owned(i.group),
                size: i.bytes,
                modified: i.modified,
                created: i.created,
                flags: i.flags,
            })
            .collect();
        let selected = slice(l.selected, l.selected_count).iter().map(|&i| i as usize).collect();
        *user.cast::<Option<ListInfo>>() = Some(ListInfo {
            window: owned(l.window),
            tab: l.tab,
            pane: Pane::from_raw(l.pane),
            folder: owned(l.folder),
            items,
            selected,
            focused: usize::try_from(l.focused).ok(),
        });
    }
}

unsafe extern "C" fn windows_sink(user: *mut c_void, windows: *const FmWindowInfo, count: usize) {
    // SAFETY: as `list_sink`.
    unsafe {
        let Some(windows) = elements(windows, count) else { return };
        let windows: Option<Vec<WindowInfo>> = windows
            .map(|w| {
                let tabs = elements(w.tabs, w.tab_count)?;
                Some(WindowInfo {
                    id: owned(w.id),
                    focused: w.focused != 0,
                    tabs: tabs
                        .map(|t| TabInfo {
                            id: t.id,
                            title: owned(t.title),
                            folder: owned(t.folder),
                            group: owned(t.group),
                            active: t.active != 0,
                            pinned: t.pinned != 0,
                            group_id: t.group_id,
                            view: View::from_raw(t.view),
                            kind: TabKind::from_raw(t.kind),
                        })
                        .collect(),
                    second_folder: Some(owned(w.second_folder)).filter(|f| !f.is_empty()),
                })
            })
            .collect();
        *user.cast::<Option<Vec<WindowInfo>>>() = windows;
    }
}

unsafe extern "C" fn clipboard_sink(user: *mut c_void, clipboard: *const FmClipboard) {
    if clipboard.is_null() {
        return;
    }
    // SAFETY: as `list_sink`.
    unsafe {
        let c = *clipboard;
        let text = owned(c.text);
        *user.cast::<Option<Clipboard>>() = Some(Clipboard {
            text: (!text.is_empty()).then_some(text),
            files: c.files.as_slice().iter().map(|&f| owned(f)).collect(),
            cut: c.cut != 0,
        });
    }
}
