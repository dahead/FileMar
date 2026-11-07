//! Hosting the window's modal dialog (the GPUI port of `crates/filemar/src/app/dialog.rs`): at most one dialog at
//! a time, drawn over a dimmed backdrop (`widgets::modal::overlay`). While it is open the window ignores shortcuts
//! (`keyboard.rs`) and the dialog has the keyboard focus; closing it gives the focus back to the file list.
//! The `open_*` functions are the entry points for commands, menus and the list.

use super::Root;
use crate::dialogs::batch_rename::{BatchRename, RenameOutcome};
use crate::dialogs::confirm::{Chosen, Confirm};
use crate::dialogs::disk_usage::{DiskUsage, UsageAction};
use crate::dialogs::group_name::{GroupName, GroupNameAnswer};
use crate::dialogs::open_with::OpenWith;
use crate::dialogs::tab_sessions::{OpenMode, SessionAction, TabSessions};
use crate::dialogs::{DialogEvent, Properties};
use crate::prefs::{Page, SettingsDialog, SettingsEvent};
use crate::shared::Shared;
use crate::theme::Palette;
use filemar_core::folder_colors::Rgb;
use filemar_core::rename::{RenameOptions, RenameResult, RenameSource};
use filemar_core::session::{SavedTabSession, TabState, WindowSession};
use gpui::{
    AnyView, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Subscription,
    Window,
};
use std::collections::HashSet;
use std::path::PathBuf;

/// The window's dialog state.
#[derive(Default)]
pub struct Dialogs {
    slot: Option<Slot>,
    /// Batch rename starts with the options used last (per window, like the egui app).
    rename_options: RenameOptions,
}

struct Slot {
    view: AnyView,
    focus: FocusHandle,
    kind: Kind,
    /// A click on the backdrop closes the dialog (not where typed input could be lost).
    closes_outside: bool,
    _sub: Subscription,
}

enum Kind {
    Settings(Entity<SettingsDialog>),
    TabSessions(Entity<TabSessions>),
    Other,
}

impl Root {
    pub fn has_dialog(&self) -> bool {
        self.dialogs.slot.is_some()
    }

    /// Shows `dialog` (replacing an open one) and gives it the keyboard focus; `on_event` handles its answers.
    fn show_dialog<V, E>(
        &mut self,
        dialog: Entity<V>,
        kind: Kind,
        closes_outside: bool,
        on_event: impl Fn(&mut Root, &E, &mut Window, &mut Context<Root>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        V: Render + Focusable + EventEmitter<E>,
        E: 'static,
    {
        let sub = cx.subscribe_in(&dialog, window, move |root, _, e: &E, window, cx| on_event(root, e, window, cx));
        let focus = dialog.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.dialogs.slot = Some(Slot { view: dialog.into(), focus, kind, closes_outside, _sub: sub });
        cx.notify();
    }

    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialogs.slot.take().is_some() {
            self.focus_list(window, cx);
            cx.notify();
        }
    }

    /// The open dialog over its backdrop (drawn last, above everything).
    pub(super) fn dialog_overlay(&self, p: &Palette, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let slot = self.dialogs.slot.as_ref()?;
        let root = cx.entity().downgrade();
        Some(crate::widgets::modal::overlay(slot.view.clone(), p, move |window, cx| {
            let _ = root.update(cx, |root, cx| root.backdrop_click(window, cx));
        }))
    }

    fn backdrop_click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slot) = &self.dialogs.slot else { return };
        let closes = match &slot.kind {
            Kind::Settings(s) => !s.read(cx).captures_keys(),
            _ => slot.closes_outside,
        };
        if closes {
            self.close_dialog(window, cx);
        } else {
            // Keep typing where the user was.
            let focus = slot.focus.clone();
            if !focus.contains_focused(window, cx) {
                window.focus(&focus, cx);
            }
        }
    }

    /// Opens the settings on `page`, or switches the open settings to it.
    pub fn open_settings(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Slot { kind: Kind::Settings(settings), .. }) = &self.dialogs.slot {
            settings.update(cx, |s, cx| s.show_page(page, window, cx));
            return;
        }
        let groups = crate::prefs::groups::MockGroups::shared(&self.id, self.tabs.tabs.len());
        let updates = crate::prefs::updates::StubUpdates::shared();
        let dialog = cx.new(|cx| SettingsDialog::new(page, String::from("GPUI"), groups, updates, window, cx));
        let kind = Kind::Settings(dialog.clone());
        self.show_dialog(
            dialog,
            kind,
            true,
            |root, _: &SettingsEvent, window, cx| root.close_dialog(window, cx),
            window,
            cx,
        );
    }

    /// Properties of `paths` (the selected items, or the shown folder when nothing is selected); `type_name` is the
    /// type of a single item from the icon cache.
    pub fn open_properties(
        &mut self,
        paths: Vec<PathBuf>,
        type_name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let shared = Shared::get(cx);
        let (platform, algorithm) = (shared.platform, shared.settings.hash_algorithm);
        let dialog = cx.new(|cx| Properties::new(platform, paths, type_name, algorithm, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            true,
            |root, _: &DialogEvent, window, cx| root.close_dialog(window, cx),
            window,
            cx,
        );
    }

    /// Batch rename of `sources` in `folder`; `existing` holds the name keys of every item of the folder.
    pub fn open_batch_rename(
        &mut self,
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let platform = Shared::get(cx).platform;
        let options = self.dialogs.rename_options.clone();
        let dialog = cx.new(|cx| BatchRename::new(platform, folder, sources, existing, options, window, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            false,
            |root, e: &RenameOutcome, window, cx| {
                if let RenameOutcome::Done { folder, result, options } = e {
                    root.dialogs.rename_options = options.clone();
                    root.renamed(folder, result, cx);
                }
                root.close_dialog(window, cx);
            },
            window,
            cx,
        );
    }

    /// After a batch rename: refresh the list. INTEGRATION: record `UndoEntry::Rename { folder, pairs: result.done }`
    /// and show "{} items renamed" / "{} not renamed – “{}”: {}" in the status bar once undo and messages exist.
    fn renamed(&mut self, _folder: &std::path::Path, result: &RenameResult, cx: &mut Context<Self>) {
        if let Some((name, e)) = result.errors.first() {
            eprintln!("{}", filemar_core::tf!("{} not renamed – “{}”: {}", result.errors.len(), name, e));
        }
        if let Some(list) = self.active_list() {
            list.update(cx, |l, cx| l.refresh(cx));
        }
    }

    /// Disk usage of `folder`; "Show in list" opens the zoomed folder in the active tab.
    pub fn open_disk_usage(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let platform = Shared::get(cx).platform;
        let dialog = cx.new(|cx| DiskUsage::new(platform, folder, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            true,
            |root, e: &UsageAction, window, cx| {
                if let (UsageAction::Go(path), Some(list)) = (e, root.active_list()) {
                    list.update(cx, |l, cx| l.navigate(path.clone(), cx));
                }
                root.close_dialog(window, cx);
            },
            window,
            cx,
        );
    }

    /// "Open with …" for `file` where the system has no dialog of its own (`!capabilities().open_with_dialog`).
    pub fn open_open_with(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let platform = Shared::get(cx).platform;
        let dialog = cx.new(|cx| OpenWith::new(platform, file, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            true,
            |root, _: &DialogEvent, window, cx| root.close_dialog(window, cx),
            window,
            cx,
        );
    }

    /// Tabs → Tab sessions.
    pub fn open_tab_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = self.tabs.tabs.len();
        let dialog = cx.new(|cx| TabSessions::new(tabs, window, cx));
        let kind = Kind::TabSessions(dialog.clone());
        self.show_dialog(
            dialog,
            kind,
            true,
            |root, e: &SessionAction, window, cx| root.tab_session_action(e, window, cx),
            window,
            cx,
        );
    }

    /// "Name the new group" / "Rename group": `on_done(group, name, color)` applies the answer to the tabs.
    pub fn open_group_name(
        &mut self,
        group: String,
        name: String,
        color: Rgb,
        new: bool,
        on_done: impl Fn(&mut Root, &str, &str, Rgb, &mut Context<Root>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| GroupName::new(group, name, color, new, window, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            false,
            move |root, e: &GroupNameAnswer, window, cx| {
                if let GroupNameAnswer::Done { group, name, color } = e {
                    on_done(root, group, name, *color, cx);
                }
                root.close_dialog(window, cx);
            },
            window,
            cx,
        );
    }

    /// A question (`dialogs::confirm`); `on_answer` gets the chosen button (the last one = cancel, also Esc and a
    /// click outside). E.g. `cx.new(|cx| Confirm::open_files(42, cx))`.
    pub fn open_confirm(
        &mut self,
        confirm: Entity<Confirm>,
        on_answer: impl Fn(&mut Root, usize, &mut Window, &mut Context<Root>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_dialog(
            confirm,
            Kind::Other,
            false,
            move |root, Chosen(i): &Chosen, window, cx| {
                root.close_dialog(window, cx);
                on_answer(root, *i, window, cx);
            },
            window,
            cx,
        );
    }

    /// Carries out an answer of the tab sessions dialog. INTEGRATION: saving and opening carry only the tabs'
    /// folders here; the tabs port replaces `saved_tabs` / `open_saved` with the full bundles (groups, views,
    /// history, shells) like the egui app's `app/tab_sessions.rs`.
    fn tab_session_action(&mut self, action: &SessionAction, window: &mut Window, cx: &mut Context<Self>) {
        use gpui::BorrowAppContext as _;
        let saved = match action {
            SessionAction::Save(name) => Some(self.saved_tabs(name.clone())),
            SessionAction::Update(i) => {
                let name = Shared::get(cx).session.tab_sessions.get(*i).map(|s| s.name.clone());
                name.map(|name| self.saved_tabs(name))
            }
            _ => None,
        };
        let mut open = None;
        let deleted = cx.update_global::<Shared, _>(|shared, _| {
            let sessions = &mut shared.session.tab_sessions;
            let mut deleted = None;
            match action {
                SessionAction::Save(_) | SessionAction::Update(_) => {
                    if let Some(saved) = saved {
                        shared.session.save_tab_session(saved);
                    }
                }
                SessionAction::Rename(i, name) => {
                    if let Some(s) = sessions.get_mut(*i) {
                        s.name = name.clone();
                    }
                }
                SessionAction::Delete(i) if *i < sessions.len() => deleted = Some(sessions.remove(*i)),
                SessionAction::Restore(session) => shared.session.save_tab_session(session.clone()),
                SessionAction::Open(i, mode) => open = sessions.get(*i).map(|s| (s.clone(), *mode)),
                _ => return None,
            }
            shared.save_session();
            deleted
        });
        match action {
            SessionAction::Close => self.close_dialog(window, cx),
            SessionAction::Open(..) => {
                self.close_dialog(window, cx);
                if let Some((saved, mode)) = open {
                    self.open_saved(&saved, mode, window, cx);
                }
            }
            SessionAction::Delete(_) => {
                if let Some(Slot { kind: Kind::TabSessions(d), .. }) = &self.dialogs.slot {
                    d.update(cx, |d, cx| {
                        d.set_deleted(deleted);
                        cx.notify();
                    });
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// The window's tabs as a saved session named `name` (folders only, see `tab_session_action`).
    fn saved_tabs(&self, name: String) -> SavedTabSession {
        let tabs = self
            .tabs
            .tabs
            .iter()
            .map(|t| TabState { path: t.path.to_string_lossy().into_owned(), ..Default::default() })
            .collect();
        let saved =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        SavedTabSession { name, tabs, groups: Vec::new(), active_tab: self.tabs.active, saved }
    }

    /// Opens a saved session in a new window, after this window's tabs, or in place of them.
    fn open_saved(&mut self, saved: &SavedTabSession, mode: OpenMode, window: &mut Window, cx: &mut Context<Self>) {
        let (tabs, _groups, active) = saved.instantiate(&mut filemar_core::ids::new_id);
        if mode == OpenMode::NewWindow {
            let session = WindowSession { tabs, active_tab: active, ..Default::default() };
            crate::open_window(session, self.font.as_ref().map(|f| f.to_string()), cx);
            return;
        }
        let old = self.tabs.tabs.len();
        let first = old;
        for tab in &tabs {
            self.tabs.open(PathBuf::from(&tab.path), Some(self.tabs.tabs.len()), false);
        }
        if mode == OpenMode::Replace {
            for _ in 0..old {
                self.tabs.close(0);
            }
        }
        let base = if mode == OpenMode::Replace { 0 } else { first };
        let index = (base + active).min(self.tabs.tabs.len().saturating_sub(1));
        self.activate_tab(index, window, cx);
    }

    /// Stand-in until the list port offers `rename_sources()`: reads the shown folder on a worker and opens batch
    /// rename for all its items.
    pub(super) fn batch_rename_shown_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let folder = list.read(cx).folder().to_path_buf();
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        let dir = folder.clone();
        crate::dialogs::spawn_worker("rename-sources", move || {
            let case = platform.path_case();
            let (mut sources, mut existing) = (Vec::new(), HashSet::new());
            let _ = platform.dir_reader().read_dir(&dir, &mut |name, meta| {
                let name = name.to_string_lossy().into_owned();
                existing.insert(case.key(&name).into_owned());
                let is_dir = meta.attrs & filemar_core::listing::ATTR_DIRECTORY != 0;
                sources.push(RenameSource { name, is_dir, modified: meta.modified });
            });
            sources.sort_by(|a, b| filemar_core::listing::sort::natural_cmp(&a.name, &b.name));
            let _ = tx.send((sources, existing));
        });
        let window_handle = window.window_handle();
        cx.spawn(async move |root, cx| {
            let Ok((sources, existing)) = rx.await else { return };
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = root.update(cx, |root, cx| root.open_batch_rename(folder, sources, existing, window, cx));
            });
        })
        .detach();
    }
}
