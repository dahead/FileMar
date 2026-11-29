//! The part of a list that the views read and change: the shown place and mode, and its parts – the items
//! ([`Content`]), which of them are shown in which order ([`Shown`]), the selection, the geometry of the last paint
//! ([`Viewport`]), the pointer – and the channel to the workers. The rest of [`super::FileList`] (loading, caching,
//! grouping, marks, search) stays out of the views' reach.

use super::content::Content;
use super::shown::Shown;
use super::viewport::Viewport;
use crate::list::built::ViewStamp;
use crate::list::deep::DeepSelection;
use crate::list::geom::V2;
use crate::list::loader::Wake;
use crate::list::pointer::PointerState;
use crate::list::receive::Async;
use crate::theme::Palette;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::{FolderPlacement, Listing, Selection, SortOrder};
use filemar_fs::path::Place;
use filemar_platform::ParentWindow;
use gpui::FocusHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;

pub(in crate::list) struct ListCore {
    /// The shown place: read through [`Self::folder`] / [`Self::place`], set only through [`Self::set_folder`], so
    /// the path and its kind stay in step.
    folder: Place,
    /// Changed only by `FileList::switch_mode` (`view.rs`), through [`Self::replace_mode`].
    mode: ViewMode,
    content: Content,
    shown: Shown,
    sel: Selection,
    /// Items selected below the shown folder (the library's books on subfolder shelves), beside `sel`.
    deep: DeepSelection,
    viewport: Viewport,
    pointer: PointerState,
    link: WorkerLink,
    focus: FocusHandle,
    /// The palette of the last render.
    palette: &'static Palette,
}

/// The items, the shown order and the selection at once, for a call that reads one while it changes another.
pub(in crate::list) struct Parts<'a> {
    pub(crate) content: &'a mut Content,
    pub(crate) shown: &'a mut Shown,
    pub(crate) sel: &'a mut Selection,
}

impl ListCore {
    pub(in crate::list) fn new(
        mode: ViewMode,
        sort: SortOrder,
        show_hidden: bool,
        folders: FolderPlacement,
        async_tx: Sender<Async>,
        wake: Wake,
        focus: FocusHandle,
    ) -> Self {
        ListCore {
            folder: Place::default(),
            mode,
            content: Content::default(),
            shown: Shown::new(sort, show_hidden, folders),
            sel: Selection::default(),
            deep: DeepSelection::default(),
            viewport: Viewport::default(),
            pointer: PointerState::default(),
            link: WorkerLink { async_tx, wake },
            focus,
            palette: crate::theme::palettes::light(),
        }
    }

    pub(in crate::list) fn content(&self) -> &Content {
        &self.content
    }

    pub(in crate::list) fn content_mut(&mut self) -> &mut Content {
        &mut self.content
    }

    /// The shown folder's items.
    pub(in crate::list) fn listing(&self) -> &Listing {
        self.content.listing()
    }

    pub(in crate::list) fn shown(&self) -> &Shown {
        &self.shown
    }

    pub(in crate::list) fn shown_mut(&mut self) -> &mut Shown {
        &mut self.shown
    }

    pub(in crate::list) fn sel(&self) -> &Selection {
        &self.sel
    }

    pub(in crate::list) fn sel_mut(&mut self) -> &mut Selection {
        &mut self.sel
    }

    pub(in crate::list) fn deep(&self) -> &DeepSelection {
        &self.deep
    }

    pub(in crate::list) fn deep_mut(&mut self) -> &mut DeepSelection {
        &mut self.deep
    }

    pub(in crate::list) fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub(in crate::list) fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }

    pub(in crate::list) fn pointer(&self) -> &PointerState {
        &self.pointer
    }

    pub(in crate::list) fn pointer_mut(&mut self) -> &mut PointerState {
        &mut self.pointer
    }

    /// The items, the shown order and the selection at once (one changed while another is read).
    pub(in crate::list) fn parts(&mut self) -> Parts<'_> {
        Parts { content: &mut self.content, shown: &mut self.shown, sel: &mut self.sel }
    }

    /// The channel of the workers' results.
    pub(in crate::list) fn link(&self) -> &WorkerLink {
        &self.link
    }

    pub(in crate::list) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The palette of the last render.
    pub(in crate::list) fn palette(&self) -> &'static Palette {
        self.palette
    }

    pub(in crate::list) fn set_palette(&mut self, palette: &'static Palette) {
        self.palette = palette;
    }

    /// The shown folder's path.
    pub(in crate::list) fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// The shown folder with its kind.
    pub(in crate::list) fn place(&self) -> &Place {
        &self.folder
    }

    /// Shows `folder` from now on: the only place the folder changes; its kind is parsed here.
    pub(in crate::list) fn set_folder(&mut self, folder: PathBuf) {
        self.folder = crate::archive::place(folder);
    }

    /// The shown folder, leaving none (the list's items go to the cache).
    pub(in crate::list) fn take_folder(&mut self) -> PathBuf {
        std::mem::take(&mut self.folder).into_path()
    }

    /// Parses the folder again: the folder reader learned whether a name like `backup.zip` is an archive or a real
    /// folder. Returns whether its kind changed.
    pub(in crate::list) fn reparse_folder(&mut self) -> bool {
        let folder = std::mem::take(&mut self.folder);
        let before = folder.kind().clone();
        self.folder = folder.reparse(&crate::archive::LearnedFolders);
        *self.folder.kind() != before
    }

    pub(in crate::list) fn mode(&self) -> ViewMode {
        self.mode
    }

    /// Sets the mode and returns the one before; only `FileList::switch_mode` calls this, so it runs the views'
    /// enter and leave.
    pub(in crate::list) fn replace_mode(&mut self, mode: ViewMode) -> ViewMode {
        std::mem::replace(&mut self.mode, mode)
    }

    /// Whether items are selected: the list's own, or (the library) below the shown folder.
    pub(in crate::list) fn has_selection(&self) -> bool {
        self.sel.count() > 0 || !self.deep.is_empty()
    }

    /// What the shown items are now.
    pub(in crate::list) fn view_stamp(&self) -> ViewStamp {
        ViewStamp { index: self.content.index_stamp(), view: self.shown.version() }
    }

    /// Below the start of the cursor item in the list's grid, if it is in view.
    pub(in crate::list) fn cursor_anchor(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let cursor = self.sel.cursor()?;
        let row = filemar_fs::listing::row_of(self.shown.view(), cursor)?;
        self.viewport.row_anchor(row).map(V2::to_point)
    }

    /// Opens `files` with their default applications on a worker (items of a ZIP file are extracted first);
    /// errors show in the status bar.
    pub(in crate::list) fn open_files(&self, files: Vec<PathBuf>) {
        let (platform, send) = (filemar_platform::current(), self.link.sender());
        // Files on a server open as local copies; saving one offers to upload it again.
        let notify = self.folder.kind().is_remote().then(|| self.link.remote_edit_notify());
        let _ = crate::worker::start("open", move || {
            let copies = match &notify {
                Some(notify) => files.iter().map(|f| crate::remote_files::open_path(f, Some(notify))).collect(),
                None => crate::remote_files::materialize(&files),
            };
            let files = match copies {
                Ok(files) => files,
                Err(e) => return send(Async::Error(filemar_i18n::tf!("common.cannot_extract_archive", e))),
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
                    send(Async::Error(filemar_i18n::tf!("common.cannot_open", name, e)));
                }
            }
        });
    }
}

/// The channel through which workers hand results to the list, and the wake-up of the task that takes them.
pub(in crate::list) struct WorkerLink {
    async_tx: Sender<Async>,
    /// Called by worker threads; wakes the foreground task that takes their results.
    wake: Wake,
}

impl WorkerLink {
    /// The channel's sending end, for a worker that sends many results and wakes the list itself.
    pub(in crate::list) fn tx(&self) -> Sender<Async> {
        self.async_tx.clone()
    }

    /// The wake-up of the task that takes the results.
    pub(in crate::list) fn wake(&self) -> Wake {
        self.wake.clone()
    }

    /// Sends a result to the list from a worker thread.
    pub(in crate::list) fn sender(&self) -> impl Fn(Async) + Send + 'static {
        let (tx, wake) = (self.async_tx.clone(), self.wake.clone());
        move |result| {
            if tx.send(result).is_ok() {
                wake();
            }
        }
    }

    /// Tells the window (through the list) about saved changes of opened server files.
    pub(in crate::list) fn remote_edit_notify(&self) -> crate::remote_files::Notify {
        let (tx, wake) = (std::sync::Mutex::new(self.async_tx.clone()), self.wake.clone());
        Arc::new(move |local, remote| {
            let sent = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Async::RemoteEdited(local, remote)).is_ok();
            if sent {
                wake();
            }
            sent
        })
    }
}
