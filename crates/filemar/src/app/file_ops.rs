//! The window's side of the file operations: starting them (delete, move to trash), following the process-wide
//! [`Operations`] global (undo entries handed back, the panel claimed, lists reloaded, folder colors following
//! moved folders), the confirmation for permanent deletes, undo (Ctrl+Z) with the window's undo stack, and short
//! messages in the status bar.

use super::Root;
use crate::ops::{self, Operations};
use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::undo::{self, UndoEntry, UndoStack};
use filemar_platform::AppInfo;
use gpui::{AppContext as _, BorrowAppContext as _, Context, Entity, FocusHandle, Window};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A status bar message stays this long.
const MESSAGE_TIME: Duration = Duration::from_secs(8);

/// The modal dialogs of the file operations.
pub enum OpsDialog {
    /// "Delete permanently" for these paths.
    ConfirmDelete(Vec<PathBuf>),
    /// "Extract to": the archives, the target folder field and the subscription to its Enter / Esc.
    ExtractTo(
        Vec<PathBuf>,
        Entity<crate::widgets::TextInput>,
        #[expect(dead_code, reason = "held to keep the subscription alive")] gpui::Subscription,
    ),
}

pub struct FileOpsState {
    /// The "File operations" panel is shown in this window.
    pub panel_open: bool,
    /// `Operations::finished` last seen (lists showing changed folders reload).
    finished_seen: u64,
    pub dialog: Option<OpsDialog>,
    pub dialog_focus: FocusHandle,
    pub undo: UndoStack,
    undo_running: bool,
    /// A paste is reading the clipboard (a second Ctrl+V meanwhile does nothing).
    pub(super) clip_reading: bool,
    /// Status bar message (text, error) and its number (a newer one replaces it).
    pub message: Option<(String, bool)>,
    message_seq: u64,
    /// Applications for "Open with" by file extension (read on a worker).
    pub(super) open_with: HashMap<String, Vec<AppInfo>>,
    /// The file drag (its address) that was already handed to the system or refused there.
    pub(super) drag_out_tried: usize,
    /// Selected error text in the operations panel (Ctrl+C copies it; any click elsewhere drops it).
    pub selection: Entity<crate::widgets::selectable::Selectable>,
    /// Where the panel is (moved / resized by the user, kept while the window is open).
    pub panel_place: crate::ops::panel::Place,
    /// A move or resize of the panel in progress.
    pub panel_drag: Option<crate::ops::panel::PanelDrag>,
    /// The panel shows only its header (kept while the window is open).
    pub panel_minimized: bool,
    /// The pointer is over the panel (it does not close by itself then).
    pub panel_hovered: bool,
    /// Operations were running at the last look (their end starts the automatic close).
    was_active: bool,
    /// The panel closes once the delay is over and the pointer is not on it.
    close_pending: bool,
    /// The cards' collapse animations.
    pub card_anims: crate::ops::card::CardAnims,
}

impl FileOpsState {
    pub fn new(cx: &mut Context<Root>) -> Self {
        FileOpsState {
            panel_open: false,
            finished_seen: 0,
            dialog: None,
            dialog_focus: cx.focus_handle(),
            undo: UndoStack::default(),
            undo_running: false,
            clip_reading: false,
            message: None,
            message_seq: 0,
            open_with: HashMap::new(),
            drag_out_tried: 0,
            selection: cx.new(crate::widgets::selectable::Selectable::new),
            panel_place: Default::default(),
            panel_drag: None,
            panel_minimized: false,
            panel_hovered: false,
            was_active: false,
            close_pending: false,
            card_anims: Default::default(),
        }
    }
}

impl Root {
    /// Connects the window to the operations and the cut mark (once, when the window opens).
    pub fn init_file_ops(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ops::init(cx);
        self.fops.finished_seen = Operations::get(cx).finished;
        cx.observe_global_in::<Operations>(window, |root, window, cx| root.ops_changed(window, cx)).detach();
        cx.observe_global::<ops::clip::CutMark>(|_, cx| cx.notify()).detach();
    }

    /// The operations changed (progress, a conflict, an operation finished).
    fn ops_changed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id.clone();
        let ops = Operations::get(cx);
        let (finished, has_undo, wants, moved) =
            (ops.finished, ops.has_undo_for(&id), ops.wants_panel(&id), !ops.moved.is_empty());
        let active = ops.active_count() > 0;
        if active {
            self.fops.close_pending = false;
        } else if self.fops.was_active && self.fops.panel_open && Shared::get(cx).settings.ops_panel_auto_close {
            self.schedule_auto_close(cx);
        }
        self.fops.was_active = active;
        // The folder watcher brings the changes into the lists; search results check on a worker which hits are
        // gone (results are not watched).
        if finished != self.fops.finished_seen {
            self.fops.finished_seen = finished;
            for list in self.all_lists() {
                list.update(cx, |l, _| l.recheck_results());
            }
        }
        if has_undo {
            let entries = cx.update_global::<Operations, _>(|ops, _| ops.take_undo(&id));
            for entry in entries {
                // The target folder reloads with the results selected.
                self.select_results(&entry, cx);
                self.fops.undo.push(entry);
            }
        }
        if moved {
            let moved = cx.update_global::<Operations, _>(|ops, _| std::mem::take(&mut ops.moved));
            cx.update_global::<Shared, _>(|shared, _| {
                if !shared.settings.folder_colors.is_empty() {
                    for (from, to) in &moved {
                        shared.settings.folder_colors.move_path(from, to);
                    }
                    shared.save_settings();
                }
            });
        }
        if wants && cx.update_global::<Operations, _>(|ops, _| ops.claim_panel(&id)) {
            self.fops.panel_open = true;
            // A conflict needs its buttons: a minimized panel shows its cards again.
            if Operations::get(cx).any_conflict() {
                self.fops.panel_minimized = false;
            }
        }
        cx.notify();
    }

    /// All operations are done: the panel closes after `metrics::OPS_AUTO_CLOSE` (time to see the result).
    fn schedule_auto_close(&mut self, cx: &mut Context<Self>) {
        self.fops.close_pending = true;
        cx.spawn(async move |root, cx| {
            cx.background_executor().timer(crate::theme::metrics::OPS_AUTO_CLOSE).await;
            let _ = root.update(cx, |root, cx| root.try_auto_close(cx));
        })
        .detach();
    }

    /// Closes the panel if the automatic close is due: nothing runs, nothing failed, no conflict waits, the setting
    /// allows it and the pointer is not on the panel (leaving it tries again).
    pub(super) fn try_auto_close(&mut self, cx: &mut Context<Self>) {
        if !self.fops.close_pending {
            return;
        }
        let ops = Operations::get(cx);
        let keep = ops.active_count() > 0 || ops.any_conflict() || ops.error_count() > 0;
        if keep || !Shared::get(cx).settings.ops_panel_auto_close || !self.fops.panel_open {
            self.fops.close_pending = false;
            return;
        }
        if self.fops.panel_hovered {
            return;
        }
        self.fops.close_pending = false;
        self.fops.panel_open = false;
        cx.notify();
    }

    /// Every list of this window: the tabs' and the second list.
    pub(super) fn all_lists(&self) -> Vec<gpui::Entity<crate::list::FileList>> {
        let tabs = self.tabs.tabs.iter().filter_map(|t| t.list.clone());
        tabs.chain(self.second.as_ref().map(|s| s.list.clone())).collect()
    }

    /// Lists of this window showing one of `folders` read it again (a drag out of the window moved files: the
    /// target may be on a file system the watcher does not see).
    pub(super) fn refresh_folders(&mut self, folders: &[PathBuf], cx: &mut Context<Self>) {
        let case = Shared::get(cx).platform.path_case();
        for list in self.all_lists() {
            let shown = list.read(cx).folder().to_path_buf();
            if folders.iter().any(|f| case.path_key(f) == case.path_key(&shown)) {
                list.update(cx, |l, cx| l.refresh_selecting(None, cx));
            }
        }
    }

    /// Selects what a finished copy or move (paste, drop) created, in the lists showing the target folder.
    fn select_results(&mut self, entry: &UndoEntry, cx: &mut Context<Self>) -> Option<PathBuf> {
        let targets: Vec<&Path> = match entry {
            UndoEntry::Created { paths } => paths.iter().map(PathBuf::as_path).collect(),
            UndoEntry::Move { pairs } => pairs.iter().map(|(_, to)| to.as_path()).collect(),
            UndoEntry::Rename { .. }
            | UndoEntry::Trashed { .. }
            | UndoEntry::Batch(_)
            | UndoEntry::Attributes { .. } => return None,
        };
        self.reload_selecting(&targets, cx)
    }

    /// Lists showing the folder of `created` reload and put the cursor on the first created item; returns that
    /// folder.
    pub(super) fn reload_selecting(&mut self, created: &[&Path], cx: &mut Context<Self>) -> Option<PathBuf> {
        let first = created.first()?;
        let folder = first.parent()?;
        let case = Shared::get(cx).platform.path_case();
        let name = first.file_name().map(|n| n.to_os_string());
        for list in self.all_lists() {
            if case.path_key(list.read(cx).folder()) == case.path_key(folder) {
                list.update(cx, |l, cx| l.refresh_selecting(name.clone(), cx));
            }
        }
        Some(folder.to_path_buf())
    }

    /// Delete: to the trash (undoable). Permanently (Shift+Del): after a confirmation.
    pub(super) fn delete_selected(&mut self, permanent: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        if list.is_read_only() {
            return;
        }
        let paths = list.selected_paths();
        if paths.is_empty() {
            return;
        }
        if permanent {
            self.open_ops_dialog(OpsDialog::ConfirmDelete(paths), window, cx);
        } else {
            ops::start(OpKind::Trash, paths, None, &self.id, cx);
        }
    }

    /// Shows a modal dialog of the file operations with the keyboard focus.
    pub(super) fn open_ops_dialog(&mut self, dialog: OpsDialog, window: &mut Window, cx: &mut Context<Self>) {
        self.fops.dialog = Some(dialog);
        self.focus_ops_dialog(window, cx);
        // Opened from a menu: the menu gives the focus back to the list when it closes, after this.
        cx.defer_in(window, |root, window, cx| root.focus_ops_dialog(window, cx));
        cx.notify();
    }

    fn focus_ops_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.fops.dialog {
            Some(OpsDialog::ExtractTo(_, input, _)) => crate::widgets::TextInput::focus(input, window, cx),
            Some(OpsDialog::ConfirmDelete(_)) => window.focus(&self.fops.dialog_focus, cx),
            None => {}
        }
    }

    pub(super) fn close_ops_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fops.dialog = None;
        self.focus_list(window, cx);
        cx.notify();
    }

    /// The confirmation was answered with "Delete".
    pub(super) fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(OpsDialog::ConfirmDelete(paths)) = self.fops.dialog.take() {
            ops::start(OpKind::Delete, paths, None, &self.id, cx);
        }
        self.close_ops_dialog(window, cx);
    }

    /// An undoable change made by this window (rename, new folder, extract). Folder colors follow renamed folders.
    pub fn record_undo(&mut self, entry: UndoEntry, cx: &mut Context<Self>) {
        if let UndoEntry::Rename { folder, pairs } = &entry {
            cx.update_global::<Shared, _>(|shared, _| {
                if !shared.settings.folder_colors.is_empty() {
                    for (old, new) in pairs {
                        shared.settings.folder_colors.move_path(&folder.join(old), &folder.join(new));
                    }
                    shared.save_settings();
                }
            });
        }
        self.fops.undo.push(entry);
    }

    pub fn can_undo(&self) -> bool {
        !self.fops.undo_running && !self.fops.undo.is_empty()
    }

    /// Ctrl+Z: reverts the newest entry on a worker.
    pub(super) fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fops.undo_running {
            return;
        }
        let Some(entry) = self.fops.undo.pop() else { return };
        self.fops.undo_running = true;
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("undo".into()).spawn(move || {
            let attrs = filemar_core::file_ops::attrs::NoAttributes;
            let reverted = undo::undo(&entry, platform.path_case(), &platform.trash(), &attrs, None);
            let _ = tx.send((entry, reverted));
        });
        cx.spawn_in(window, async move |root, cx| {
            let result = rx.await;
            let _ = root.update(cx, |root, cx| {
                root.fops.undo_running = false;
                if let Ok((entry, reverted)) = result {
                    root.undo_finished(entry, reverted, cx);
                }
            });
        })
        .detach();
    }

    fn undo_finished(&mut self, entry: UndoEntry, reverted: undo::Reverted, cx: &mut Context<Self>) {
        let errors = reverted.errors;
        if let Some(redo) = reverted.redo {
            self.fops.undo.push_redo(redo);
        }
        // Folder colors go back with the renamed or moved folders that were reverted.
        cx.update_global::<Shared, _>(|shared, _| {
            if !shared.settings.folder_colors.is_empty()
                && colors_back(&mut shared.settings.folder_colors, &entry, &errors)
            {
                shared.save_settings();
            }
        });
        self.refresh_folders(&entry.folders(), cx);
        let what = undo_what(&entry);
        let (text, error) = match &errors[..] {
            [] => (tf!("Undone: {}", what), false),
            [(path, e)] => (tf!("Could not undo {} for “{}”: {}", what, path.display(), e), true),
            [(_, e), ..] => (tf!("Could not undo {} for {} items: {}", what, errors.len(), e), true),
        };
        self.show_message(text, error, cx);
    }

    /// Shows a message in the status bar for a few seconds (`error`: in the error color).
    pub fn show_message(&mut self, text: String, error: bool, cx: &mut Context<Self>) {
        self.fops.message_seq += 1;
        let seq = self.fops.message_seq;
        self.fops.message = Some((text, error));
        cx.spawn(async move |root, cx| {
            cx.background_executor().timer(MESSAGE_TIME).await;
            let _ = root.update(cx, |root, cx| {
                if root.fops.message_seq == seq {
                    root.fops.message = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

/// Moves the colors of the folders `entry` renamed or moved back (not those in `errors`); true if any moved.
fn colors_back(
    colors: &mut filemar_core::folder_colors::FolderColors,
    entry: &UndoEntry,
    errors: &[(PathBuf, String)],
) -> bool {
    let failed = |p: &Path| errors.iter().any(|(e, _)| e == p);
    let mut moved = false;
    match entry {
        UndoEntry::Rename { folder, pairs } => {
            for (old, new) in pairs.iter().filter(|(_, new)| !failed(&folder.join(new))) {
                colors.move_path(&folder.join(new), &folder.join(old));
                moved = true;
            }
        }
        UndoEntry::Move { pairs } => {
            for (from, to) in pairs.iter().filter(|(_, to)| !failed(to)) {
                colors.move_path(to, from);
                moved = true;
            }
        }
        UndoEntry::Batch(entries) => {
            for e in entries.iter().rev() {
                moved |= colors_back(colors, e, errors);
            }
        }
        UndoEntry::Created { .. } | UndoEntry::Trashed { .. } | UndoEntry::Attributes { .. } => {}
    }
    moved
}

/// "rename", "move", … for the undo message.
fn undo_what(entry: &UndoEntry) -> &'static str {
    match entry {
        UndoEntry::Rename { .. } => t("rename"),
        UndoEntry::Move { .. } => t("move"),
        UndoEntry::Created { .. } => t("copy"),
        UndoEntry::Trashed { .. } => t("delete"),
        UndoEntry::Batch(entries) => entries.first().map_or(t("rename"), undo_what),
        UndoEntry::Attributes { .. } => t("attribute change"),
    }
}
