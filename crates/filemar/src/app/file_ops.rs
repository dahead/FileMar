//! The window's side of the file operations, the `Transfers` part: following the process-wide [`Operations`] global
//! (undo entries handed back, cards claimed, lists reloaded, folder colors following moved folders, refused
//! operations reported), recording undo steps (undo and redo), lists reading changed folders again, and
//! short messages in the status bar.

use super::Root;
use super::compare;
use super::file_ops;
use super::op_cards::OpCards;
use super::part::{WinCx, WindowRequest};
use super::transfer_to::OpsDialogs;
use super::undo::UndoSteps;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::list::FileList;
use crate::ops::{self, FinishSeq, Operations};
use crate::tag_index::TagIndexService;
use filemar_core::undo::UndoEntry;
use filemar_ui_base::notice::{Notice, Severity, Shown};
use filemar_ui_base::theme::Palette;
use filemar_ui_base::theme::Tone;
use gpui::{
    AnyElement, App, BorrowAppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled as _, div,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A status bar message stays this long.
const MESSAGE_TIME: Duration = Duration::from_secs(8);

/// The file operations of one window, an aggregate of the parts below: the undo stack ([`UndoSteps`]),
/// the operations' cards ([`OpCards`]), the modal dialog ([`OpsDialogs`]) and the
/// status bar message; the operations seen finished, a paste reading the clipboard, the file drag handed to the
/// system.
pub(super) struct Transfers {
    pub(super) undo: UndoSteps,
    pub(super) cards: OpCards,
    pub(super) dialogs: OpsDialogs,
    message: StatusMessage,
    /// `Operations::finished` last seen (lists showing changed folders reload).
    finished_seen: FinishSeq,
    /// A paste is reading the clipboard (a second Ctrl+V meanwhile does nothing).
    clip_reading: bool,
    /// The file drag (its address) that was already handed to the system or refused there.
    drag_out_tried: usize,
}

/// The status bar message and its number (a newer one replaces it).
#[derive(Default)]
struct StatusMessage {
    shown: Option<Shown>,
    seq: u64,
}

impl Transfers {
    pub(super) fn new(cx: &mut Context<Root>) -> Self {
        Transfers {
            undo: UndoSteps::default(),
            cards: OpCards::new(cx),
            dialogs: OpsDialogs::new(cx),
            message: StatusMessage::default(),
            finished_seen: FinishSeq::default(),
            clip_reading: false,
            drag_out_tried: 0,
        }
    }

    /// Connects the window to the operations and the cut mark (once, when the window opens).
    pub(super) fn connect(&mut self, wcx: &mut WinCx<'_, '_>) {
        crate::sync::init(wcx.cx);
        self.finished_seen = Operations::get(wcx.cx).handover().finished();
        wcx.cx
            .observe_global_in::<Operations>(wcx.window, |root, window, cx| {
                root.with_part(file_ops::at, window, cx, Transfers::ops_changed);
            })
            .detach();
        wcx.cx.observe_global::<ops::clip::CutMark>(|_, cx| cx.notify()).detach();
    }

    pub(super) fn clip_reading(&self) -> bool {
        self.clip_reading
    }

    pub(super) fn set_clip_reading(&mut self, reading: bool) {
        self.clip_reading = reading;
    }

    /// Whether the file drag `key` was handed to the system or refused there already.
    pub(super) fn drag_out_tried(&self, key: usize) -> bool {
        self.drag_out_tried == key
    }

    pub(super) fn set_drag_out_tried(&mut self, key: usize) {
        self.drag_out_tried = key;
    }

    /// Notes `Operations::finished` as seen; returns the value seen before when it changed.
    fn seen_finished(&mut self, finished: FinishSeq) -> Option<FinishSeq> {
        (finished != self.finished_seen).then(|| std::mem::replace(&mut self.finished_seen, finished))
    }

    /// Shows `notice` in the status bar for a few seconds.
    pub(super) fn show_message(&mut self, notice: Notice, cx: &mut Context<Root>) {
        self.show_shown(notice.shown(), cx);
    }

    /// Shows a worded notice in the status bar for a few seconds.
    pub(super) fn show_shown(&mut self, shown: Shown, cx: &mut Context<Root>) {
        self.message.seq += 1;
        let seq = self.message.seq;
        self.message.shown = Some(shown);
        cx.spawn(async move |root, cx| {
            cx.background_executor().timer(MESSAGE_TIME).await;
            let _ = root.update(cx, |root, cx| {
                let message = &mut root.transfers.message;
                if message.seq == seq {
                    message.shown = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The message in the status bar (left, after the list's text).
    pub(super) fn message_element(&self, p: &Palette) -> Option<AnyElement> {
        let shown = self.message.shown.as_ref()?;
        let color = match shown.severity {
            Severity::Error => Tone::Warning.color(p),
            Severity::Info => p.text_secondary,
        };
        Some(div().min_w_0().truncate().text_color(color).child(shown.text.clone()).into_any_element())
    }
}

impl Transfers {
    /// The operations changed (progress, a conflict, an operation finished).
    pub(super) fn ops_changed(&mut self, wcx: &mut WinCx<'_, '_>) {
        let id = wcx.read.id().to_owned();
        let ops = Operations::get(wcx.cx);
        let (finished, has_undo, wants, moved, refused) = (
            ops.handover().finished(),
            ops.handover().has_undo_for(&id),
            ops.tasks().wants_cards(&id),
            ops.handover().has_moved(),
            ops.handover().has_refused_for(&id),
        );
        // The folder watcher brings the changes into the lists; each list follows the rest itself (search hits,
        // compare views, the views' scanned subfolders, a server or trash folder read again).
        if let Some(seen) = self.seen_finished(finished) {
            let changed: Vec<PathBuf> = Operations::get(wcx.cx).handover().changed_since(seen);
            for pane in wcx.read.all_panes() {
                pane.update(wcx.cx, |p, cx| p.files_changed(&changed, cx));
            }
            wcx.later(compare::at, move |c, wcx| c.files_changed(&changed, wcx.read, wcx.cx));
        }
        if has_undo {
            let entries = wcx.cx.update_global::<Operations, _>(|ops, _| ops.handover_mut().take_undo(&id));
            for (entry, op) in entries {
                // The target folder reloads with the results selected.
                select_results(&entry, wcx);
                self.record_undo(entry, wcx);
                self.undo.name_top(op);
            }
        }
        if moved {
            let moved = wcx.cx.update_global::<Operations, _>(|ops, _| ops.handover_mut().take_moved());
            SettingsStore::change_if(wcx.cx, |settings| {
                let colored = !settings.list.folder_colors.is_empty();
                for m in moved.iter().filter(|_| colored) {
                    settings.list.folder_colors.move_path(&m.from, &m.to);
                }
                colored
            });
            for m in &moved {
                tags_follow(&m.from, &m.to, wcx.cx);
            }
        }
        // A decision is waiting: folded single cards fold out, so its buttons are in reach.
        if wants && wcx.cx.update_global::<Operations, _>(|ops, _| ops.claim_cards(&id)) {
            self.cards.open();
        }
        if refused {
            for refusal in wcx.cx.update_global::<Operations, _>(|ops, _| ops.handover_mut().take_refused(&id)) {
                self.show_message(Notice::failure(refusal), wcx.cx);
            }
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Lists of this window showing one of `folders` read it again (a drag out of the window moved files: the
    /// target may be on a file system the watcher does not see), and subfolders compared below them are compared
    /// again (undo and redo may change files deep inside).
    pub(super) fn refresh_folders(&mut self, folders: &[PathBuf], wcx: &mut WinCx<'_, '_>) {
        let case = filemar_platform::current().path_case();
        for list in wcx.read.all_lists() {
            let shown = list.read(wcx.cx).folder().to_path_buf();
            if folders.iter().any(|f| case.path_key(f) == case.path_key(&shown)) {
                list.update(wcx.cx, |l, cx| l.refresh_selecting(None, cx));
            } else {
                list.update(wcx.cx, |l, cx| l.recheck_compared(folders, cx));
            }
        }
        let folders = folders.to_vec();
        wcx.later(compare::at, move |c, wcx| c.files_changed(&folders, wcx.read, wcx.cx));
    }

    /// An undoable change made by this window (rename, new folder, extract, a finished operation). Folder colors,
    /// favorites and the window's tabs showing them follow renamed folders.
    pub(super) fn record_undo(&mut self, entry: UndoEntry, wcx: &mut WinCx<'_, '_>) {
        fn renames(entry: &UndoEntry, out: &mut Vec<(PathBuf, PathBuf)>) {
            match entry {
                UndoEntry::Rename { folder, renames } => {
                    out.extend(
                        renames
                            .iter()
                            .map(|r| (folder.join(&r.old).into_path_buf(), folder.join(&r.new).into_path_buf())),
                    );
                }
                UndoEntry::Batch(entries) => entries.iter().for_each(|e| renames(e, out)),
                _ => {}
            }
        }
        let mut renamed = Vec::new();
        renames(&entry, &mut renamed);
        if !renamed.is_empty() {
            SettingsStore::change_if(wcx.cx, |settings| {
                let colored = !settings.list.folder_colors.is_empty();
                for (old, new) in renamed.iter().filter(|_| colored) {
                    settings.list.folder_colors.move_path(old, new);
                }
                favorites_follow(settings, &renamed) || colored
            });
            for (old, new) in &renamed {
                tags_follow(old, new, wcx.cx);
            }
            wcx.later(workspace::at, move |w, wcx| w.lists_follow(&renamed, wcx));
        }
        // The caller names the operation when the step is one (`ops_changed`).
        self.undo.push(entry);
    }
}

/// Selects what a finished copy or move (paste, drop) created, in the lists showing the target folder.
fn select_results(entry: &UndoEntry, wcx: &mut WinCx<'_, '_>) -> Option<PathBuf> {
    let targets: Vec<&Path> = match entry {
        UndoEntry::Created { paths } => paths.iter().map(|p| p.as_path()).collect(),
        UndoEntry::Move { moves } => moves.iter().map(|m| m.to.as_path()).collect(),
        UndoEntry::Rename { .. }
        | UndoEntry::Trashed { .. }
        | UndoEntry::Batch(_)
        | UndoEntry::Tags { .. }
        | UndoEntry::Linked { .. }
        | UndoEntry::Unlinked { .. }
        | UndoEntry::SavedSearch { .. } => return None,
    };
    reload_selecting(&targets, &wcx.read.all_lists(), wcx.cx)
}

/// Those of `lists` showing the folder of `created` reload and put the cursor on the first created item; returns that
/// folder.
pub(super) fn reload_selecting(created: &[&Path], lists: &[Entity<FileList>], cx: &mut App) -> Option<PathBuf> {
    let first = created.first()?;
    let folder = first.parent()?;
    let case = filemar_platform::current().path_case();
    let name = first.file_name().map(|n| n.to_os_string());
    for list in lists {
        if case.path_key(list.read(cx).folder()) == case.path_key(folder) {
            list.update(cx, |l, cx| l.refresh_selecting(name.clone(), cx));
        }
    }
    Some(folder.to_path_buf())
}

impl Root {
    /// Shows `notice` in the status bar for a few seconds: the window's entry for workers' results, which have no
    /// window to call a part with.
    pub(crate) fn show_message(&mut self, notice: Notice, cx: &mut Context<Self>) {
        self.transfers.show_message(notice, cx);
    }

    /// The same for a notice worded already: the window's entry for the process (`windows::show_notice`).
    pub(crate) fn show_shown(&mut self, shown: Shown, cx: &mut Context<Self>) {
        self.transfers.show_shown(shown, cx);
    }
}

/// The favorites at or below the renamed or moved paths (`(from, to)`) follow them; returns whether any changed.
pub(super) fn favorites_follow(settings: &mut filemar_core::settings::Settings, moved: &[(PathBuf, PathBuf)]) -> bool {
    let case = filemar_platform::current().path_case();
    let mut changed = false;
    for (from, to) in moved {
        let (Some(from), Some(to)) = (crate::archive::item_path(from), crate::archive::item_path(to)) else { continue };
        changed |= settings.navigation.favorites.follow_move(&from, &to, case);
    }
    changed
}

super::part::part_at!(
    /// The transfers part, for [`Root::with_part`].
    at: Transfers = transfers
);

/// The item at `from` is at `to` now: the tag index follows (it keeps only items on this computer).
fn tags_follow(from: &Path, to: &Path, cx: &App) {
    if let (Some(from), Some(to)) = (crate::archive::local_path(from), crate::archive::local_path(to)) {
        TagIndexService::get(cx).send(crate::tag_index::Msg::Move(from, to));
    }
}
