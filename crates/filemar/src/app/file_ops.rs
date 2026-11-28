//! The window's side of the file operations: starting them (delete, move to trash), following the process-wide
//! [`Operations`] global (undo entries handed back, cards claimed, lists reloaded, folder colors following moved
//! folders, refused operations reported), the confirmation for permanent deletes, recording undo steps (undo and
//! redo: `undo.rs`), and short messages in the status bar.

use super::Root;
use crate::commands::Cmd;
use crate::dialogs::confirm::Confirm;
use crate::ops::{self, Operations};
use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::undo::{UndoEntry, UndoStack};
use filemar_platform::AppInfo;
use gpui::{App, AppContext as _, BorrowAppContext as _, Context, Entity, FocusHandle, Window};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A status bar message stays this long.
const MESSAGE_TIME: Duration = Duration::from_secs(8);

/// The modal dialogs of the file operations.
pub enum OpsDialog {
    /// "Extract to": the archives, the target folder field and the subscription to its Enter / Esc.
    ExtractTo(
        Vec<PathBuf>,
        Entity<crate::widgets::TextInput>,
        #[expect(dead_code, reason = "held to keep the subscription alive")] gpui::Subscription,
    ),
    /// "Copy to" / "Move to" (`transfer_to.rs`): the operation, the target folder field and the subscription to its
    /// Enter / Esc.
    TransferTo(
        OpKind,
        Entity<crate::widgets::TextInput>,
        #[expect(dead_code, reason = "held to keep the subscription alive")] gpui::Subscription,
    ),
}

pub struct FileOpsState {
    /// With three or more cards: the single cards are folded out above the summary card.
    stack_open: bool,
    /// The fold-out as it animates (0 = folded in), and the height of the single cards, measured while painting.
    stack_anim: crate::anim::Anim,
    stack_height: std::rc::Rc<std::cell::Cell<f32>>,
    /// The operation whose undo step is the newest on [`FileOpsState::undo`] (its done card offers Undo).
    undo_top: Option<u64>,
    /// `Operations::finished` last seen (lists showing changed folders reload).
    finished_seen: u64,
    dialog: Option<OpsDialog>,
    dialog_focus: FocusHandle,
    undo: UndoStack,
    undo_running: bool,
    /// The folder "Copy to" / "Move to" used last in this window.
    last_target: Option<PathBuf>,
    /// A paste is reading the clipboard (a second Ctrl+V meanwhile does nothing).
    clip_reading: bool,
    /// Status bar message (text, error) and its number (a newer one replaces it).
    message: Option<(String, bool)>,
    message_seq: u64,
    /// Applications for "Open with" by file extension (read on a worker).
    open_with: HashMap<String, Vec<AppInfo>>,
    /// The file drag (its address) that was already handed to the system or refused there.
    drag_out_tried: usize,
    /// Selected error text in an operation's card (Ctrl+C copies it; any click elsewhere drops it).
    selection: Entity<crate::widgets::selectable::Selectable>,
}

impl FileOpsState {
    pub fn new(cx: &mut Context<Root>) -> Self {
        FileOpsState {
            stack_open: false,
            stack_anim: crate::anim::Anim::new(0.0),
            stack_height: Default::default(),
            undo_top: None,
            finished_seen: 0,
            dialog: None,
            dialog_focus: cx.focus_handle(),
            undo: UndoStack::default(),
            undo_running: false,
            last_target: None,
            clip_reading: false,
            message: None,
            message_seq: 0,
            open_with: HashMap::new(),
            drag_out_tried: 0,
            selection: cx.new(crate::widgets::selectable::Selectable::new),
        }
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.undo_running && !self.undo.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.undo_running && self.undo.can_redo()
    }

    /// Takes the newest step to undo (`redo`: the newest undone step to do again); `None` when there is none or one
    /// is being reverted.
    pub(super) fn take_step(&mut self, redo: bool) -> Option<UndoEntry> {
        let entry = if redo {
            if !self.can_redo() {
                return None;
            }
            self.undo.pop_redo()?
        } else {
            if !self.can_undo() {
                return None;
            }
            self.undo.pop()?
        };
        self.undo_top = None;
        Some(entry)
    }

    /// A step is being reverted (or done again) on a worker.
    pub(super) fn set_undo_running(&mut self, running: bool) {
        self.undo_running = running;
    }

    /// The step that redoes a reverted one (`redone`: undoes it again after a redo).
    pub(super) fn push_inverse(&mut self, inverse: UndoEntry, redone: bool) {
        if redone {
            self.undo.push_redone(inverse);
        } else {
            self.undo.push_redo(inverse);
        }
    }

    pub(super) fn undo_top(&self) -> Option<u64> {
        self.undo_top
    }

    pub(super) fn stack_open(&self) -> bool {
        self.stack_open
    }

    pub(super) fn toggle_stack(&mut self) {
        self.stack_open = !self.stack_open;
    }

    /// The fold-out of the single cards at `now`: its share (0 = folded in) and whether it moves.
    pub(super) fn stack_fold(&mut self, now: f64, duration: f32) -> (f32, bool) {
        let anim = &mut self.stack_anim;
        anim.set(if self.stack_open { 1.0 } else { 0.0 }, now, duration);
        (anim.get(now, duration), anim.is_moving(now, duration))
    }

    /// The single cards' height, measured while painting.
    pub(super) fn stack_height(&self) -> std::rc::Rc<std::cell::Cell<f32>> {
        self.stack_height.clone()
    }

    pub(super) fn selection(&self) -> &Entity<crate::widgets::selectable::Selectable> {
        &self.selection
    }

    pub(super) fn dialog(&self) -> Option<&OpsDialog> {
        self.dialog.as_ref()
    }

    pub(super) fn dialog_focus(&self) -> &FocusHandle {
        &self.dialog_focus
    }

    /// The open dialog's field gets the keyboard.
    fn focus_dialog(&self, window: &mut Window, cx: &mut App) {
        match &self.dialog {
            Some(OpsDialog::ExtractTo(_, input, _) | OpsDialog::TransferTo(_, input, _)) => {
                crate::widgets::TextInput::focus(input, window, cx)
            }
            None => {}
        }
    }

    pub(super) fn last_target(&self) -> Option<&PathBuf> {
        self.last_target.as_ref()
    }

    pub(super) fn set_last_target(&mut self, target: PathBuf) {
        self.last_target = Some(target);
    }

    pub(super) fn clip_reading(&self) -> bool {
        self.clip_reading
    }

    pub(super) fn set_clip_reading(&mut self, reading: bool) {
        self.clip_reading = reading;
    }

    /// The status bar message: text and whether it is an error.
    pub(super) fn message(&self) -> Option<&(String, bool)> {
        self.message.as_ref()
    }

    /// The applications for files with extension `ext` (the context menu's Open with submenu), once read.
    pub(super) fn open_with(&self, ext: &str) -> Option<&Vec<AppInfo>> {
        self.open_with.get(ext)
    }

    pub(super) fn store_open_with(&mut self, ext: String, apps: Vec<AppInfo>) {
        self.open_with.insert(ext, apps);
    }

    /// Whether the file drag `key` was handed to the system or refused there already.
    pub(super) fn drag_out_tried(&self, key: usize) -> bool {
        self.drag_out_tried == key
    }

    pub(super) fn set_drag_out_tried(&mut self, key: usize) {
        self.drag_out_tried = key;
    }

    /// Notes `Operations::finished` as seen; returns the value seen before when it changed.
    fn seen_finished(&mut self, finished: u64) -> Option<u64> {
        (finished != self.finished_seen).then(|| std::mem::replace(&mut self.finished_seen, finished))
    }

    /// Folds the single cards out (a decision is waiting).
    fn open_stack(&mut self) {
        self.stack_open = true;
    }

    /// A new undo step; the caller names its operation when the step is one.
    fn push_undo(&mut self, entry: UndoEntry) {
        self.undo.push(entry);
        self.undo_top = None;
    }

    /// Operation `op` made the newest undo step (its done card offers Undo).
    fn name_undo_top(&mut self, op: u64) {
        self.undo_top = Some(op);
    }

    fn set_dialog(&mut self, dialog: Option<OpsDialog>) {
        self.dialog = dialog;
    }

    /// Shows `text` in the status bar for a few seconds (`error`: in the error color).
    fn show_message(&mut self, text: String, error: bool, cx: &mut Context<Root>) {
        self.message_seq += 1;
        let seq = self.message_seq;
        self.message = Some((text, error));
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

impl Root {
    /// Connects the window to the operations and the cut mark (once, when the window opens).
    pub fn init_file_ops(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ops::init(cx);
        crate::sync::init(cx);
        self.fops.seen_finished(Operations::get(cx).finished);
        cx.observe_global_in::<Operations>(window, |root, window, cx| root.ops_changed(window, cx)).detach();
        cx.observe_global::<ops::clip::CutMark>(|_, cx| cx.notify()).detach();
    }

    /// The operations changed (progress, a conflict, an operation finished).
    fn ops_changed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id.clone();
        let ops = Operations::get(cx);
        let (finished, has_undo, wants, moved, refused) = (
            ops.finished,
            ops.has_undo_for(&id),
            ops.wants_cards(&id),
            !ops.moved.is_empty(),
            ops.has_refused_for(&id),
        );
        // The folder watcher brings the changes into the lists (server folders are read again); search results
        // check on a worker which hits are gone (results are not watched); the landscape scans its subfolders again
        // when one of them changed (the watcher sees only the shown folder).
        if let Some(seen) = self.fops.seen_finished(finished) {
            let changed: Vec<PathBuf> =
                Operations::get(cx).changed.iter().filter(|(seq, _)| *seq > seen).map(|(_, f)| f.clone()).collect();
            for list in self.all_lists() {
                list.update(cx, |l, cx| {
                    l.recheck_results(&changed);
                    l.recheck_compared(&changed, cx);
                    l.scape_folders_changed(&changed, cx);
                    l.library_folders_changed(&changed, cx);
                    l.deep_recheck(&changed);
                });
            }
            // Servers and the trash have no watcher: they are read again; folders compared with subfolders are
            // compared again.
            self.compare_files_changed(&changed, cx);
            let unwatched: Vec<PathBuf> = changed
                .into_iter()
                .filter(|f| {
                    let kind = crate::archive::kind_of(f);
                    kind.is_remote() || kind.is_trash()
                })
                .collect();
            if !unwatched.is_empty() {
                self.refresh_folders(&unwatched, cx);
            }
        }
        if has_undo {
            let entries = cx.update_global::<Operations, _>(|ops, _| ops.take_undo(&id));
            for (entry, op) in entries {
                // The target folder reloads with the results selected.
                self.select_results(&entry, cx);
                self.record_undo(entry, cx);
                self.fops.name_undo_top(op);
            }
        }
        if moved {
            let moved = cx.update_global::<Operations, _>(|ops, _| std::mem::take(&mut ops.moved));
            cx.update_global::<Shared, _>(|shared, cx| {
                if !shared.settings.folder_colors.is_empty() {
                    for (from, to) in &moved {
                        shared.settings.folder_colors.move_path(from, to);
                    }
                    shared.save_settings(cx);
                }
                for (from, to) in moved {
                    shared.tag_index.send(crate::tag_index::Msg::Move(from, to));
                }
            });
        }
        // A decision is waiting: folded single cards fold out, so its buttons are in reach.
        if wants && cx.update_global::<Operations, _>(|ops, _| ops.claim_cards(&id)) {
            self.fops.open_stack();
        }
        if refused {
            for text in cx.update_global::<Operations, _>(|ops, _| ops.take_refused(&id)) {
                self.show_message(text, true, cx);
            }
        }
        cx.notify();
    }

    /// Every list of this window (each half of a split view is a tab).
    pub(super) fn all_lists(&self) -> Vec<gpui::Entity<crate::list::FileList>> {
        self.tabs.tabs.iter().filter_map(|t| t.list.clone()).collect()
    }

    /// The tabs showing a renamed or moved folder (`(from, to)`) or one below it show it under its new path, a tab
    /// not shown yet reads it there, and Back / Forward follow it.
    pub(super) fn lists_follow(&mut self, moved: &[(PathBuf, PathBuf)], cx: &mut Context<Self>) {
        let case = filemar_platform::current().path_case();
        let rebase = |path: &Path| moved.iter().find_map(|(from, to)| case.rebase(path, from, to));
        for tab in &mut self.tabs.tabs {
            for (from, to) in moved {
                tab.history.moved(from, to, case);
            }
            if tab.list.is_none()
                && !tab.terms.shell_tab
                && let Some(new) = rebase(tab.path())
            {
                tab.set_path(new);
            }
        }
        self.tabs.changed = true;
        for list in self.all_lists() {
            let Some(new) = rebase(list.read(cx).folder()) else { continue };
            list.update(cx, |l, cx| l.show_folder(new, cx));
        }
    }

    /// Lists of this window showing one of `folders` read it again (a drag out of the window moved files: the
    /// target may be on a file system the watcher does not see), and subfolders compared below them are compared
    /// again (undo and redo may change files deep inside).
    pub(super) fn refresh_folders(&mut self, folders: &[PathBuf], cx: &mut Context<Self>) {
        let case = filemar_platform::current().path_case();
        for list in self.all_lists() {
            let shown = list.read(cx).folder().to_path_buf();
            if folders.iter().any(|f| case.path_key(f) == case.path_key(&shown)) {
                list.update(cx, |l, cx| l.refresh_selecting(None, cx));
            } else {
                list.update(cx, |l, cx| l.recheck_compared(folders, cx));
            }
        }
        self.compare_files_changed(folders, cx);
    }

    /// Selects what a finished copy or move (paste, drop) created, in the lists showing the target folder.
    fn select_results(&mut self, entry: &UndoEntry, cx: &mut Context<Self>) -> Option<PathBuf> {
        let targets: Vec<&Path> = match entry {
            UndoEntry::Created { paths } => paths.iter().map(PathBuf::as_path).collect(),
            UndoEntry::Move { pairs } => pairs.iter().map(|(_, to)| to.as_path()).collect(),
            UndoEntry::Rename { .. }
            | UndoEntry::Trashed { .. }
            | UndoEntry::Batch(_)
            | UndoEntry::Attributes { .. }
            | UndoEntry::Tags { .. }
            | UndoEntry::Linked { .. }
            | UndoEntry::Unlinked { .. }
            | UndoEntry::SavedSearch { .. } => return None,
        };
        self.reload_selecting(&targets, cx)
    }

    /// Lists showing the folder of `created` reload and put the cursor on the first created item; returns that
    /// folder.
    pub(super) fn reload_selecting(&mut self, created: &[&Path], cx: &mut Context<Self>) -> Option<PathBuf> {
        let first = created.first()?;
        let folder = first.parent()?;
        let case = filemar_platform::current().path_case();
        let name = first.file_name().map(|n| n.to_os_string());
        for list in self.all_lists() {
            if case.path_key(list.read(cx).folder()) == case.path_key(folder) {
                list.update(cx, |l, cx| l.refresh_selecting(name.clone(), cx));
            }
        }
        Some(folder.to_path_buf())
    }

    /// Delete: to the trash (undoable). Permanently (Shift+Del): after a confirmation, unless the setting
    /// "Confirm before deleting permanently" is off. On a server, which has no trash, always permanently and
    /// always after a confirmation. The selection, or the pane's row (a tag or saved search there is deleted as
    /// such).
    pub(super) fn delete_selected(&mut self, permanent: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.pane_target().filter(|r| r.tag.is_some() || r.saved_search).cloned() {
            return self.delete_side_row(&row, window, cx);
        }
        // The platformer view only ever throws away into the trash, asking first for many files.
        if let Some(list) = self.picked_list().filter(|l| l.read(cx).is_plat()) {
            list.update(cx, |l, cx| l.view_command(Cmd::PlatThrowAway, cx));
            return;
        }
        let Some(picked) = self.picked(cx) else { return };
        let paths: Vec<PathBuf> = picked.items.into_iter().map(|(path, _)| path).collect();
        if paths.is_empty() {
            return;
        }
        let remote = crate::archive::kind_of(&picked.folder).is_remote();
        if !permanent && !remote {
            ops::start(OpKind::Trash, paths, None, &self.id, cx);
        } else if !Shared::get(cx).settings.confirm_delete_permanently && !remote {
            ops::start(OpKind::Delete, paths, None, &self.id, cx);
        } else {
            let question = match &paths[..] {
                [one] => {
                    let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    filemar_core::tf!("ops.permanently_delete", name)
                }
                _ => filemar_core::tn!("ops.permanently_delete_items", paths.len()),
            };
            let buttons = vec![t("common.delete").into(), t("common.cancel").into()];
            let text = t(if remote {
                filemar_core::tr_mark!("remote.delete_no_trash")
            } else {
                filemar_core::tr_mark!("ops.cannot_undone")
            });
            let confirm = cx.new(|cx| Confirm::new(question, text, buttons, cx).dangerous());
            let paths = std::cell::RefCell::new(paths);
            let answer = move |root: &mut Root, answer, _: &mut Window, cx: &mut Context<Root>| {
                if answer == 0 {
                    ops::start(OpKind::Delete, paths.take(), None, &root.id, cx);
                }
            };
            self.open_confirm(confirm, answer, window, cx);
        }
    }

    /// Files the platformer view threw away go to the trash (undoable); `ask` tells how many files and bytes they
    /// are when there are so many that the user is asked first.
    pub(super) fn trash_thrown(
        &mut self,
        paths: Vec<PathBuf>,
        ask: Option<filemar_core::plat::discard::Measured>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = ask else { return ops::start(OpKind::Trash, paths, None, &self.id, cx) };
        let mut size = String::new();
        crate::list::format::size_human(m.bytes, &mut size);
        let question = if m.complete {
            filemar_core::tn!("plat.trash_ask", m.files as usize, m.files, size)
        } else {
            filemar_core::tn!("plat.trash_ask_more", m.files as usize, m.files, size)
        };
        let buttons = vec![t("plat.throw_away").into(), t("common.cancel").into()];
        let confirm = cx.new(|cx| Confirm::new(question, t("plat.trash_ask_text"), buttons, cx));
        let paths = std::cell::RefCell::new(paths);
        let answer = move |root: &mut Root, answer, _: &mut Window, cx: &mut Context<Root>| {
            if answer == 0 {
                ops::start(OpKind::Trash, paths.take(), None, &root.id, cx);
            }
        };
        self.open_confirm(confirm, answer, window, cx);
    }

    /// Shows a modal dialog of the file operations with the keyboard focus.
    pub(super) fn open_ops_dialog(&mut self, dialog: OpsDialog, window: &mut Window, cx: &mut Context<Self>) {
        self.fops.set_dialog(Some(dialog));
        self.fops.focus_dialog(window, cx);
        // Opened from a menu: the menu gives the focus back to the list when it closes, after this.
        cx.defer_in(window, |root, window, cx| root.fops.focus_dialog(window, cx));
        cx.notify();
    }

    pub(super) fn close_ops_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fops.set_dialog(None);
        self.focus_list(window, cx);
        cx.notify();
    }

    /// An undoable change made by this window (rename, new folder, extract, a finished operation). Folder colors,
    /// favorites and the window's tabs showing them follow renamed folders.
    pub fn record_undo(&mut self, entry: UndoEntry, cx: &mut Context<Self>) {
        fn renames(entry: &UndoEntry, out: &mut Vec<(PathBuf, PathBuf)>) {
            match entry {
                UndoEntry::Rename { folder, pairs } => {
                    out.extend(pairs.iter().map(|(old, new)| (folder.join(old), folder.join(new))));
                }
                UndoEntry::Batch(entries) => entries.iter().for_each(|e| renames(e, out)),
                _ => {}
            }
        }
        let mut renamed = Vec::new();
        renames(&entry, &mut renamed);
        if !renamed.is_empty() {
            cx.update_global::<Shared, _>(|shared, cx| {
                if !shared.settings.folder_colors.is_empty() {
                    for (old, new) in &renamed {
                        shared.settings.folder_colors.move_path(old, new);
                    }
                    shared.save_settings(cx);
                }
                if favorites_follow(shared, &renamed) {
                    shared.save_settings(cx);
                }
                for (old, new) in &renamed {
                    shared.tag_index.send(crate::tag_index::Msg::Move(old.clone(), new.clone()));
                }
            });
            self.lists_follow(&renamed, cx);
        }
        // The caller names the operation when the step is one (`ops_changed`).
        self.fops.push_undo(entry);
    }

    /// Shows a message in the status bar for a few seconds (`error`: in the error color).
    pub fn show_message(&mut self, text: String, error: bool, cx: &mut Context<Self>) {
        self.fops.show_message(text, error, cx);
    }
}

/// The favorites at or below the renamed or moved paths (`(from, to)`) follow them; returns whether any changed.
pub(super) fn favorites_follow(shared: &mut Shared, moved: &[(PathBuf, PathBuf)]) -> bool {
    let case = filemar_platform::current().path_case();
    let settings = &mut shared.settings;
    let mut changed = false;
    for (from, to) in moved {
        changed |= filemar_core::navigation::follow_move(
            &mut settings.favorites,
            &mut settings.hidden_favorites,
            from,
            to,
            case,
        );
    }
    changed
}
