//! What the commands do with the list: open, go up, select, change the view and zoom, folder colors, copy paths.

use super::receive::{Async, Destination};
use super::{FileList, ListEvent};
use crate::action_error::Action;
use crate::list::view_states::ViewStates;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::{FileName, Item, ItemLocation, LocalPath, PathKey, Place, unique_name};
use filemar_fs::rename::RenameSource;
use filemar_fs::server::NewItem;
use filemar_i18n::{Choice, tr_mark};
use filemar_ui_base::notice::Notice;
use filemar_view::view_cx::ViewEvent;
use gpui::Context;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Opening more files at once than this asks first.
pub(super) const MAX_OPEN_AT_ONCE: usize = 16;

/// What New creates in the shown folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NewEntry {
    Folder,
    TextDocument,
}

/// What "Select by pattern" does with the matching items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatternAction {
    Select,
    Deselect,
}

impl Choice for PatternAction {
    const ALL: &'static [Self] = &[PatternAction::Select, PatternAction::Deselect];

    fn label(self) -> &'static str {
        match self {
            PatternAction::Select => tr_mark!("select.select"),
            PatternAction::Deselect => tr_mark!("select.deselect"),
        }
    }
}

impl FileList {
    /// Whether items are selected: the list's own, or (the library) below the shown folder.
    pub(crate) fn has_selection(&self) -> bool {
        self.core.has_selection()
    }

    pub(crate) fn selected_count(&self) -> usize {
        self.core.sel().count() + self.core.deep().count()
    }

    /// Whether the list shows a place and `test` holds for it (`Place::takes_items`, `Place::items_local`, …).
    pub(crate) fn place_is(&self, test: impl FnOnce(&Place) -> bool) -> bool {
        self.core.place_is(test)
    }

    /// Enter / double-click: a single folder (or ZIP file) is opened in the list, files with their default
    /// application. Opening many files at once emits [`ListEvent::ConfirmOpen`] first.
    pub(in crate::list) fn open_selected(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.open_items(views, false, cx);
    }

    /// Opens the selection after the user confirmed opening many files.
    pub(in crate::list) fn open_selected_confirmed(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.open_items(views, true, cx);
    }

    fn open_items(&mut self, views: &mut ViewStates, confirmed: bool, cx: &mut Context<Self>) {
        if self.has_view_targets(views) {
            let targets = self.targets(views);
            return self.open_view_targets(views, targets, confirmed, cx);
        }
        if !self.core.deep().is_empty() {
            return self.open_with_deep(views, confirmed, cx);
        }
        let items: Vec<ItemIx> = self.core.sel().in_order(self.core.shown().view()).collect();
        // A folder, or an archive file that opens as one (not on a server: a file there).
        let enters = |place: &Place| self.core.listing().item(items[0]).is_dir() || matches!(place, Place::Archive(_));
        if let [item] = items[..]
            && let Some(place) = self.info().item_place(&self.core, item).filter(enters)
        {
            self.navigate(views, place, cx);
            return;
        }
        let info = self.info();
        let files: Vec<ItemLocation> = items
            .iter()
            .filter(|&&i| !self.core.listing().item(i).is_dir())
            .filter_map(|&i| info.item_location(&self.core, i))
            .collect();
        if files.is_empty() {
            return;
        }
        if files.len() > MAX_OPEN_AT_ONCE && !confirmed {
            cx.emit(ListEvent::ConfirmOpen(files.len()));
            return;
        }
        if self.core.place().is_some_and(Place::items_local) {
            // Files inside a ZIP file or on a server have no lasting local path: they are not remembered.
            cx.emit(ListEvent::View(ViewEvent::Opened(files.iter().filter_map(ItemLocation::item_path).collect())));
        }
        self.open_files(files);
    }

    /// Opens a selection that includes items below the shown folder: one folder in the list, else the files with
    /// their default applications (many only after [`ListEvent::ConfirmOpen`]).
    fn open_with_deep(&mut self, views: &mut ViewStates, confirmed: bool, cx: &mut Context<Self>) {
        let items = self.selected_items();
        if let [one] = &items[..]
            && one.is_folder()
        {
            return self.navigate_path(views, &one.path, cx);
        }
        let files: Vec<ItemLocation> =
            items.iter().filter(|i| !i.is_folder()).filter_map(|i| crate::archive::item_location(&i.path)).collect();
        if files.is_empty() {
            return;
        }
        if files.len() > MAX_OPEN_AT_ONCE && !confirmed {
            return cx.emit(ListEvent::ConfirmOpen(files.len()));
        }
        cx.emit(ListEvent::View(ViewEvent::Opened(files.iter().filter_map(ItemLocation::item_path).collect())));
        self.open_files(files);
    }

    /// Opens `files` with their default applications on a worker (items of a ZIP file are extracted first);
    /// errors show in the status bar.
    pub(crate) fn open_files(&self, files: Vec<ItemLocation>) {
        let (platform, send) = (filemar_platform::current(), self.link.sender());
        // Files on a server open as local copies; saving one offers to upload it again.
        let notify = self.core.place().is_some_and(Place::is_remote).then(|| self.link.remote_edit_notify());
        filemar_ui_base::worker::spawn("open", move || {
            let copies = match &notify {
                Some(notify) => files.iter().map(|f| crate::remote_files::open_path(f, Some(notify))).collect(),
                None => crate::remote_files::materialize(&files),
            };
            let files = match copies {
                Ok(files) => files,
                Err(e) => return send(Async::failed(Action::Extract.failed(e))),
            };
            let single = files.len() == 1;
            for path in files {
                // A shortcut to a folder opens the folder here, not in the system's file manager.
                if let Some(target) = platform.items().shortcut_target(&path).filter(|t| t.is_dir()) {
                    let destination = if single { Destination::Here } else { Destination::NewTab };
                    send(Async::OpenFolder(LocalPath::from_system(target), destination));
                    continue;
                }
                if let Err(e) = platform.launcher().open(&path, None) {
                    send(Async::failed(Action::Open(path.into_path_buf()).failed(e)));
                }
            }
        });
    }

    /// Where a context menu opened with the keyboard appears (window coordinates): below the start of the cursor
    /// item, if it is in view.
    pub(in crate::list) fn context_anchor(&self, views: &ViewStates) -> Option<gpui::Point<gpui::Pixels>> {
        self.read_view(views, |v, vcx| v.context_anchor(vcx))
    }

    /// The focused item for previews: the cursor if it is selected, else the first selected item.
    pub(crate) fn current_item(&self) -> Option<Item> {
        let item = self
            .core
            .sel()
            .cursor()
            .filter(|&c| self.core.sel().is_selected(c))
            .or_else(|| self.core.sel().in_order(self.core.shown().view()).next())?;
        Some(Item::new(self.item_path(item), self.core.listing().item(item).kind()))
    }

    /// What batch rename needs: the folder, the selected items in view order and the name keys of the folder's
    /// items. `None` when the selection spans several folders (search results).
    pub(crate) fn rename_sources(&self) -> Option<(PathBuf, Vec<RenameSource>, HashSet<PathKey>)> {
        let items: Vec<ItemIx> = self.core.sel().in_order(self.core.shown().view()).collect();
        let folder = self.item_folder(*items.first()?);
        if self.finding.in_search() && items.iter().any(|&i| self.item_folder(i) != folder) {
            return None;
        }
        let sources = items
            .iter()
            .filter_map(|&i| {
                let it = self.core.listing().item(i);
                let name = FileName::new(self.core.listing().name(i))?;
                Some(RenameSource { name, kind: it.kind(), modified: it.modified })
            })
            .collect();
        let case = filemar_platform::current().path_case();
        let existing = self
            .core
            .listing()
            .ixs()
            .filter(|&i| {
                !self.core.listing().item(i).is_removed()
                    && (!self.finding.in_search() || self.item_folder(i) == folder)
            })
            .map(|i| case.path_key(Path::new(self.core.listing().os_name(i))))
            .collect();
        Some((folder, sources, existing))
    }

    /// Shows `notice` in the status bar.
    pub(crate) fn show_message(&mut self, notice: Notice, cx: &mut Context<Self>) {
        self.browsing.set_message(notice);
        cx.notify();
    }

    /// Creates "New folder" or "New text document.txt" with the first free name on a worker; the new item is then
    /// selected and renamed.
    pub(crate) fn create_new(&mut self, what: NewEntry) {
        let (name, new) = match what {
            NewEntry::Folder => (tr_mark!("common.new_folder"), NewItem::Folder),
            NewEntry::TextDocument => (tr_mark!("list.new_text_document_txt"), NewItem::File(Vec::new())),
        };
        self.create_item(filemar_i18n::t(name), new);
    }

    /// Writes `bytes` as a new file named like `name` (first free variant) on a worker; it is then selected and
    /// renamed like a new text document (pasted images and text).
    pub(crate) fn create_file_with(&mut self, name: &'static str, bytes: Vec<u8>) {
        self.create_item(name, NewItem::File(bytes));
    }

    /// Creates `new` named like `name` (first free variant) on a worker; it is then selected and renamed.
    fn create_item(&mut self, name: &'static str, new: NewItem) {
        let remote = self.core.place().is_some_and(Place::is_remote);
        let (dir, send) = (self.core.folder().to_path_buf(), self.sender());
        filemar_ui_base::worker::spawn("create", move || {
            use std::io::Write as _;
            if remote {
                let created = filemar_fs::server::create(filemar_remote::hub(), &dir, name, &new);
                return send(remote_created(&dir, name, created));
            }
            let path = unique_name(&dir, name, new.name_shape(), None);
            let result = match &new {
                NewItem::Folder => std::fs::create_dir(&path),
                NewItem::File(bytes) => std::fs::File::create_new(&path).and_then(|mut f| f.write_all(bytes)),
            };
            send(created_result(path, result));
        });
    }

    /// Ctrl+Enter: the selected folders open in new tabs ([`ViewEvent::OpenInNewTab`] each).
    pub(in crate::list) fn open_selected_in_new_tabs(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        for place in self.selected_folder_paths(views).iter().filter_map(|p| crate::archive::place_of(p)) {
            cx.emit(ListEvent::View(ViewEvent::OpenInNewTab(place)));
        }
    }

    /// Shows the parent folder with the folder we came from selected.
    pub(in crate::list) fn go_up(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        let Some(place) = self.core.place() else { return };
        let Some(parent) = place.parent(true) else { return };
        // In "This PC" a drive's item is named by its whole root path.
        let child = match place.name() {
            Some(name) if parent != Place::ThisPc => name.to_os_string(),
            _ => self.core.folder().as_os_str().to_os_string(),
        };
        self.navigate(views, parent, cx);
        self.browsing.reselect(vec![child]);
        if !self.browsing.is_reading() {
            self.apply_reselect(cx);
        }
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let p = self.core.parts();
        let (view, sel) = (p.shown.view(), p.sel);
        sel.select_all(view);
        cx.notify();
    }

    pub(crate) fn select_none(&mut self, cx: &mut Context<Self>) {
        self.core.sel_mut().clear();
        self.deep_clear();
        cx.notify();
    }

    pub(crate) fn invert_selection(&mut self, cx: &mut Context<Self>) {
        let p = self.core.parts();
        let (view, sel) = (p.shown.view(), p.sel);
        sel.invert(view);
        cx.notify();
    }

    /// How many shown items match `patterns`.
    pub(crate) fn count_pattern(&self, patterns: &filemar_fs::listing::NamePatterns) -> usize {
        self.core.shown().view().iter().filter(|&&i| patterns.matches(self.core.listing().lower(i))).count()
    }

    /// Selects or deselects the shown items whose names match `patterns`. Selecting moves the cursor to the first
    /// match, so it is in view.
    pub(crate) fn select_by_pattern(
        &mut self,
        patterns: &filemar_fs::listing::NamePatterns,
        action: PatternAction,
        cx: &mut Context<Self>,
    ) {
        let select = action == PatternAction::Select;
        let mut first = None;
        let listing = self.core.content().shared();
        let p = self.core.parts();
        let (view, sel) = (p.shown.view(), p.sel);
        for &item in view {
            if patterns.matches(listing.lower(item)) {
                sel.set(item, select);
                first.get_or_insert(item);
            }
        }
        if let (Some(item), true) = (first, select) {
            self.core.sel_mut().set_cursor(Some(item));
            self.core.sel_mut().set_anchor(Some(item));
            self.core.viewport_mut().scroll_mut().to_item = Some(item);
        }
        cx.notify();
    }

    /// The targets' paths (or the folder itself if there are none) as text in `format`.
    pub(in crate::list) fn target_paths_as(
        &self,
        views: &ViewStates,
        format: filemar_core::copy_path::PathFormat,
    ) -> String {
        let mut paths = self.targets(views).paths();
        if paths.is_empty() {
            paths.push(self.core.folder().to_path_buf());
        }
        filemar_core::copy_path::format_paths(paths.iter().map(PathBuf::as_path), format)
    }
}

/// The result of making the new item `path`: [`Async::Created`] or the error with the item's name.
/// [`created_result`] for an item made on a server (named by the free name found there).
fn remote_created(dir: &std::path::Path, name: &str, created: std::io::Result<PathBuf>) -> Async {
    match created {
        Ok(path) => Async::Created(path),
        Err(e) => created_result(dir.join(name), Err(e)),
    }
}

fn created_result(path: PathBuf, result: std::io::Result<()>) -> Async {
    match result {
        Ok(()) => Async::Created(path),
        Err(e) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Async::failed(Action::Create(name).failed(e))
        }
    }
}
