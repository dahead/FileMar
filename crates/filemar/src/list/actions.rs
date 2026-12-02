//! What the commands do with the list: open, go up, select, change the view and zoom, folder colors, copy paths.

use super::receive::Async;
use super::{FileList, ListEvent};
use crate::list::view_states::ViewStates;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::unique_name;
use filemar_fs::rename::RenameSource;
use filemar_i18n::tr_mark;
use filemar_platform::ParentWindow;
use gpui::Context;
use std::collections::HashSet;
use std::path::PathBuf;

/// Opening more files at once than this asks first.
pub(super) const MAX_OPEN_AT_ONCE: usize = 16;

impl FileList {
    /// Whether items are selected: the list's own, or (the library) below the shown folder.
    pub(crate) fn has_selection(&self) -> bool {
        self.core.has_selection()
    }

    pub(crate) fn selected_count(&self) -> usize {
        self.core.sel().count() + self.core.deep().count()
    }

    /// Number of selected archives that can be extracted.
    pub(crate) fn selected_archives(&self) -> usize {
        self.selection_summary().archives
    }

    /// Extract here / to can run: archives are selected, on this computer and not inside another archive (an
    /// archive in an archive is not unpacked from there; it ended in an error card).
    pub(crate) fn can_extract(&self) -> bool {
        self.selected_archives() > 0 && !self.is_remote() && !self.core.place().kind().in_archive()
    }

    /// Items inside a ZIP file (and virtual folders) cannot be changed.
    pub(crate) fn is_read_only(&self) -> bool {
        !self.core.place().kind().takes_items()
    }

    /// The folder is on a server: writable, but its items are not on this computer (no tags, media facts, folder
    /// sizes, links or thumbnails; opened through a temporary copy).
    pub(crate) fn is_remote(&self) -> bool {
        self.core.place().kind().is_remote()
    }

    /// The items are files on this computer that can be read and changed in place.
    pub(crate) fn has_local_items(&self) -> bool {
        self.core.place().kind().items_local()
    }

    /// Number of selected folders (folder colors apply to folders only).
    pub(crate) fn selected_folders(&self) -> usize {
        self.selection_summary().folders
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
        if let [item] = items[..]
            && (self.core.listing().item(item).is_dir()
                || (crate::archive::is_archive_name(self.core.listing().name(item)) && !self.is_remote()))
        {
            let path = self.item_path(item);
            self.navigate(views, path, cx);
            return;
        }
        let files: Vec<_> =
            items.iter().filter(|&&i| !self.core.listing().item(i).is_dir()).map(|&i| self.item_path(i)).collect();
        if files.is_empty() {
            return;
        }
        if files.len() > MAX_OPEN_AT_ONCE && !confirmed {
            cx.emit(ListEvent::ConfirmOpen(files.len()));
            return;
        }
        if self.has_local_items() {
            // Files inside a ZIP file or on a server have no lasting local path: they are not remembered.
            cx.emit(ListEvent::Opened(files.clone()));
        }
        self.open_files(files);
    }

    /// Opens a selection that includes items below the shown folder: one folder in the list, else the files with
    /// their default applications (many only after [`ListEvent::ConfirmOpen`]).
    fn open_with_deep(&mut self, views: &mut ViewStates, confirmed: bool, cx: &mut Context<Self>) {
        let items = self.selected_items();
        if let [(path, true)] = &items[..] {
            return self.navigate(views, path.clone(), cx);
        }
        let files: Vec<PathBuf> = items.into_iter().filter(|(_, dir)| !dir).map(|(path, _)| path).collect();
        if files.is_empty() {
            return;
        }
        if files.len() > MAX_OPEN_AT_ONCE && !confirmed {
            return cx.emit(ListEvent::ConfirmOpen(files.len()));
        }
        cx.emit(ListEvent::Opened(files.clone()));
        self.open_files(files);
    }

    /// Opens `files` with their default applications on a worker (items of a ZIP file are extracted first);
    /// errors show in the status bar.
    pub(crate) fn open_files(&self, files: Vec<PathBuf>) {
        let (platform, send) = (filemar_platform::current(), self.link.sender());
        // Files on a server open as local copies; saving one offers to upload it again.
        let notify = self.core.place().kind().is_remote().then(|| self.link.remote_edit_notify());
        let _ = filemar_ui_base::worker::start("open", move || {
            let copies = match &notify {
                Some(notify) => files.iter().map(|f| crate::remote_files::open_path(f, Some(notify))).collect(),
                None => crate::remote_files::materialize(&files),
            };
            let files = match copies {
                Ok(files) => files,
                Err(e) => return send(Async::error(filemar_i18n::tf!("common.cannot_extract_archive", e))),
            };
            let single = files.len() == 1;
            for path in files {
                // A shortcut to a folder opens the folder here, not in the system's file manager.
                if let Some(target) = platform.items().shortcut_target(&path).filter(|t| t.is_dir()) {
                    send(Async::OpenFolder(target, !single));
                    continue;
                }
                if let Err(e) = platform.launcher().open(&path, ParentWindow::default()) {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    send(Async::error(filemar_i18n::tf!("common.cannot_open", name, e)));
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
    pub(crate) fn current_item(&self) -> Option<(PathBuf, bool)> {
        let item = self
            .core
            .sel()
            .cursor()
            .filter(|&c| self.core.sel().is_selected(c))
            .or_else(|| self.core.sel().in_order(self.core.shown().view()).next())?;
        Some((self.item_path(item), self.core.listing().item(item).is_dir()))
    }

    /// What batch rename needs: the folder, the selected items in view order and the name keys of the folder's
    /// items. `None` when the selection spans several folders (search results).
    pub(crate) fn rename_sources(&self) -> Option<(PathBuf, Vec<RenameSource>, HashSet<String>)> {
        let items: Vec<ItemIx> = self.core.sel().in_order(self.core.shown().view()).collect();
        let folder = self.item_folder(*items.first()?);
        if self.finding.in_search() && items.iter().any(|&i| self.item_folder(i) != folder) {
            return None;
        }
        let sources = items
            .iter()
            .map(|&i| {
                let it = self.core.listing().item(i);
                RenameSource {
                    name: self.core.listing().name(i).to_owned(),
                    is_dir: it.is_dir(),
                    modified: it.modified,
                }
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
            .map(|i| case.key(self.core.listing().name(i)).into_owned())
            .collect();
        Some((folder, sources, existing))
    }

    /// Shows a message in the status bar (`error`: in the error color).
    pub(crate) fn show_message(&mut self, text: String, error: bool, cx: &mut Context<Self>) {
        self.browsing.set_message(text, error);
        cx.notify();
    }

    /// Creates "New folder" (or "New text document.txt" with `folder = false`) with the first free name on a
    /// worker; the new item is then selected and renamed.
    pub(crate) fn create_new(&mut self, folder: bool) {
        let (dir, remote, send) = (self.core.folder().to_path_buf(), self.is_remote(), self.sender());
        let _ = filemar_ui_base::worker::start("create", move || {
            let name = filemar_i18n::t(if folder {
                tr_mark!("common.new_folder")
            } else {
                tr_mark!("list.new_text_document_txt")
            });
            if remote {
                let created = filemar_fs::server::create(filemar_remote::hub(), &dir, name, folder, &[]);
                return send(remote_created(&dir, name, created));
            }
            let path = unique_name(&dir, name, folder, None);
            let result = if folder { std::fs::create_dir(&path) } else { std::fs::File::create_new(&path).map(drop) };
            send(created_result(path, result));
        });
    }

    /// Writes `bytes` as a new file named like `name` (first free variant) on a worker; it is then selected and
    /// renamed like a new text document (pasted images and text).
    pub(crate) fn create_file_with(&mut self, name: &'static str, bytes: Vec<u8>) {
        let (dir, remote, send) = (self.core.folder().to_path_buf(), self.is_remote(), self.sender());
        let _ = filemar_ui_base::worker::start("create", move || {
            use std::io::Write as _;
            if remote {
                let created = filemar_fs::server::create(filemar_remote::hub(), &dir, name, false, &bytes);
                return send(remote_created(&dir, name, created));
            }
            let path = unique_name(&dir, name, false, None);
            let result = std::fs::File::create_new(&path).and_then(|mut f| f.write_all(&bytes));
            send(created_result(path, result));
        });
    }

    /// Ctrl+Enter: the selected folders open in new tabs ([`ListEvent::OpenInNewTab`] each).
    pub(in crate::list) fn open_selected_in_new_tabs(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        for path in self.selected_folder_paths(views) {
            cx.emit(ListEvent::OpenInNewTab(path));
        }
    }

    /// Shows the parent folder with the folder we came from selected.
    pub(in crate::list) fn go_up(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        let Some(parent) = self.core.place().parent(true) else { return };
        // In "This PC" a drive's item is named by its whole root path.
        let child = match self.core.folder().file_name() {
            Some(name) if !crate::archive::kind_of(&parent).is_this_pc() => name.to_string_lossy().into_owned(),
            _ => self.core.folder().to_string_lossy().into_owned(),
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

    /// Selects (or with `select = false` deselects) the shown items whose names match `patterns`. The cursor moves to the first match, so it is in view.
    pub(crate) fn select_by_pattern(
        &mut self,
        patterns: &filemar_fs::listing::NamePatterns,
        select: bool,
        cx: &mut Context<Self>,
    ) {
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
        let mut paths: Vec<String> =
            self.targets(views).items.into_iter().map(|t| t.path.to_string_lossy().into_owned()).collect();
        if paths.is_empty() {
            paths.push(self.core.folder().to_string_lossy().into_owned());
        }
        let style = filemar_core::copy_path::PathStyle::native();
        filemar_core::copy_path::format_paths(paths.iter().map(String::as_str), format, style)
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
            Async::error(filemar_i18n::tf!("list.cannot_create", name, e))
        }
    }
}
