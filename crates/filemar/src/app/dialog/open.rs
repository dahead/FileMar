//! The modal dialogs' entry points for commands, menus and the list: settings, properties, batch rename, disk
//! usage, open with, pattern select, tags, servers, tab sessions and confirmations.

use super::super::Root;
use super::Kind;
use crate::dialogs::batch_rename::{BatchRename, RenameOutcome};
use crate::dialogs::confirm::{Chosen, Confirm};
use crate::dialogs::connect_server::{ConnectEvent, ConnectServer};
use crate::dialogs::disk_usage::{DiskUsage, UsageAction};
use crate::dialogs::open_with::OpenWith;
use crate::dialogs::pattern_select::{PatternEvent, PatternSelect};
use crate::dialogs::tab_sessions::{SessionAction, TabSessions};
use crate::dialogs::{DialogEvent, Properties};
use crate::prefs::{Page, SettingsDialog, SettingsEvent};
use crate::shared::Shared;
use filemar_fs::listing::NamePatterns;
use filemar_fs::rename::{RenameResult, RenameSource};
use gpui::{AppContext as _, BorrowAppContext as _, Context, Entity, Window};
use std::collections::HashSet;
use std::path::PathBuf;

impl Root {
    /// Opens the settings on `page`, or switches the open settings to it.
    pub(crate) fn open_settings(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_at(page, None, window, cx);
    }

    /// [`Self::open_settings`] scrolled to the section headed by message id `section`.
    pub(crate) fn open_settings_at(
        &mut self,
        page: Page,
        section: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialogs.show_settings_page(page, section, window, cx) {
            return;
        }
        let groups = super::super::group_host::WindowGroups::shared(&self.id);
        let updates = super::super::update_host::SharedUpdates::shared();
        let renderer = renderer_name(window);
        let tag_host = super::super::tagging::window_tags(cx.weak_entity());
        let sync_host = super::super::sync::window_sync(cx.weak_entity());
        let saved_search_host = super::super::saved_searches::window_saved_searches(cx.weak_entity());
        let dialog = cx.new(|cx| {
            let mut d = SettingsDialog::new(page, renderer, groups, updates, window, cx);
            d.set_tag_host(tag_host);
            d.set_sync_host(sync_host);
            d.set_saved_search_host(saved_search_host);
            if let Some(section) = section {
                d.scroll_to_section(section);
            }
            d
        });
        let kind = Kind::Settings(dialog.clone());
        self.show_dialog(
            dialog,
            kind,
            true,
            |_| Some(SettingsEvent::Close),
            |root, _: &SettingsEvent, window, cx| root.close_dialog(window, cx),
            window,
            cx,
        );
    }

    /// Properties of `paths` (the selected items, or the shown folder when nothing is selected); `volumes`: they are
    /// drives (capacity and free space instead of counting their files).
    pub(crate) fn open_properties(
        &mut self,
        paths: Vec<PathBuf>,
        volumes: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let algorithm = Shared::get(cx).settings.hash_algorithm;
        let dialog = cx.new(|cx| Properties::new(paths, volumes, algorithm, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            true,
            |_| Some(DialogEvent::Close),
            |root, _: &DialogEvent, window, cx| root.close_dialog(window, cx),
            window,
            cx,
        );
    }

    /// F2 with several items, or Edit → Rename multiple: batch rename of the active list's selection.
    pub(in crate::app) fn batch_rename_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        if !list.read(cx).items_editable() {
            return;
        }
        let Some((folder, sources, existing)) = list.read(cx).rename_sources() else {
            let text = filemar_i18n::t("app.items_several_folders_cannot").to_string();
            list.update(cx, |l, cx| l.show_message(text, true, cx));
            return;
        };
        self.open_batch_rename(folder, sources, existing, window, cx);
    }

    /// Batch rename of `sources` in `folder`; `existing` holds the name keys of every item of the folder.
    pub(crate) fn open_batch_rename(
        &mut self,
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = self.dialogs.rename_options.clone();
        let dialog = cx.new(|cx| BatchRename::new(folder, sources, existing, options, window, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            false,
            |d: &BatchRename| (!d.running).then_some(RenameOutcome::Cancelled),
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

    /// After a batch rename: the renames go on the undo stack, the list reads the folder again and the status bar
    /// says what happened.
    fn renamed(&mut self, folder: &std::path::Path, result: &RenameResult, cx: &mut Context<Self>) {
        if !result.done.is_empty() {
            let entry =
                filemar_core::undo::UndoEntry::Rename { folder: folder.to_path_buf(), pairs: result.done.clone() };
            self.record_undo(entry, cx);
        }
        let message = match result.errors.first() {
            Some(e) => {
                let (n, name) = (result.errors.len(), e.path.file_name().unwrap_or_default().to_string_lossy());
                (filemar_i18n::tn!("app.not_renamed", n, n, name, e.message), true)
            }
            None => (filemar_i18n::tn!("app.items_renamed", result.done.len()), false),
        };
        if let Some(list) = self.active_list() {
            list.update(cx, |l, cx| {
                l.refresh(cx);
                l.show_message(message.0, message.1, cx);
            });
        }
    }

    /// Disk usage of `folder`; "Show in list" opens the zoomed folder in the active tab.
    pub(crate) fn open_disk_usage(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.new(|cx| DiskUsage::new(folder, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            true,
            |_| Some(UsageAction::Close),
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
    pub(crate) fn open_open_with(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let notify = self.edit_notify(cx);
        let dialog = cx.new(|cx| OpenWith::new(file, notify, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            true,
            |_| Some(DialogEvent::Close),
            |root, _: &DialogEvent, window, cx| root.close_dialog(window, cx),
            window,
            cx,
        );
    }

    /// Edit → Select by pattern (select or deselect) for the active list; the status bar shows the new selection.
    pub(in crate::app) fn open_pattern_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let last = self.dialogs.pattern.clone();
        let dialog = cx.new(|cx| PatternSelect::new(list, &last, window, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            true,
            |_| Some(PatternEvent::Cancel),
            |root, e: &PatternEvent, window, cx| {
                root.close_dialog(window, cx);
                let PatternEvent::Apply { pattern, select } = e else { return };
                root.dialogs.pattern = pattern.clone();
                let (Some(list), Some(patterns)) = (root.active_list(), NamePatterns::new(pattern)) else { return };
                // The status bar shows the new selection count.
                list.update(cx, |l, cx| l.select_by_pattern(&patterns, *select, cx));
            },
            window,
            cx,
        );
    }

    /// "New tag…" (`old = None`) or "Edit tag…" of the tag `old`: name and color.
    pub(in crate::app) fn open_tag_edit(&mut self, old: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        use crate::dialogs::tag_edit::{TagEdit, TagEditEvent};
        let defs = Shared::get(cx).settings.tags.clone().unwrap_or_default();
        let current = old.as_deref().and_then(|o| defs.iter().find(|d| d.name == o));
        let (name, color) = match current {
            Some(d) => (d.name.clone(), d.color),
            None => (String::new(), super::super::tagging::unused_color(&defs)),
        };
        let dialog = cx.new(|cx| TagEdit::new(old, &name, color, window, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            false,
            |_| Some(TagEditEvent::Cancel),
            |root, e: &TagEditEvent, window, cx| {
                root.close_dialog(window, cx);
                if let TagEditEvent::Done { old, name, color } = e {
                    root.tag_edited(old.as_deref(), name, *color, cx);
                }
            },
            window,
            cx,
        );
    }

    /// Tools → Connect to server (both systems), also a remembered server's entry: filled with `server` (address
    /// and user; `None`: the address connected last). The share is shown once it is connected.
    pub(in crate::app) fn open_connect_server(
        &mut self,
        server: Option<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (address, user) = server.unwrap_or_else(|| (self.dialogs.server.clone(), String::new()));
        let dialog = cx.new(|cx| ConnectServer::new(&address, &user, window, cx));
        let entity = dialog.clone();
        self.show_dialog(
            dialog,
            Kind::Other,
            false,
            |_| Some(ConnectEvent::Cancel),
            move |root, e: &ConnectEvent, window, cx| {
                root.dialogs.server = entity.read(cx).address(cx);
                if let ConnectEvent::Connected { folder, remember } = e {
                    if let Some((address, user)) = remember {
                        cx.update_global::<Shared, _>(|s, cx| {
                            s.settings.cloud.remember_server(address, user);
                            s.save_settings(cx);
                        });
                    }
                    Shared::get(cx).network.check_now();
                    root.go(folder.clone(), cx);
                }
                root.close_dialog(window, cx);
            },
            window,
            cx,
        );
    }

    /// Tools → Disconnect (both systems): network drives, mounts and remembered servers.
    pub(in crate::app) fn open_disconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::dialogs::disconnect::{Disconnect, DisconnectEvent};
        let dialog = cx.new(Disconnect::new);
        self.show_dialog(
            dialog,
            Kind::Other,
            false,
            |_| Some(DisconnectEvent::Close),
            |root, e: &DisconnectEvent, window, cx| match e {
                DisconnectEvent::Close => root.close_dialog(window, cx),
                DisconnectEvent::Disconnect(path) if crate::remote_files::disconnect(path) => {}
                DisconnectEvent::Disconnect(path) => {
                    let shared = Shared::get(cx);
                    shared.network.connect(path.clone(), None);
                }
                DisconnectEvent::Forget(address) => cx.update_global::<Shared, _>(|s, cx| {
                    s.settings.cloud.forget_server(address);
                    s.save_settings(cx);
                }),
            },
            window,
            cx,
        );
    }

    /// Tabs → Tab sessions.
    pub(crate) fn open_tab_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = self.tabs.tabs.len();
        let dialog = cx.new(|cx| TabSessions::new(tabs, window, cx));
        let kind = Kind::TabSessions(dialog.clone());
        self.show_dialog(
            dialog,
            kind,
            true,
            |_| Some(SessionAction::Close),
            |root, e: &SessionAction, window, cx| root.tab_session_answer(e, window, cx),
            window,
            cx,
        );
    }

    /// A question (`dialogs::confirm`); `on_answer` gets the chosen button (the last one = cancel, also Esc and a
    /// click outside). E.g. `cx.new(|cx| Confirm::open_files(42, cx))`.
    pub(crate) fn open_confirm(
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
            |c: &Confirm| Some(Chosen(c.cancel_index())),
            move |root, Chosen(i): &Chosen, window, cx| {
                root.close_dialog(window, cx);
                on_answer(root, *i, window, cx);
            },
            window,
            cx,
        );
    }

    /// An answer of the tab sessions dialog: carried out by the tabs (`tab_sessions.rs`); a deleted session can be
    /// brought back from the dialog until it closes.
    fn tab_session_answer(&mut self, action: &SessionAction, window: &mut Window, cx: &mut Context<Self>) {
        if let SessionAction::Open(i, crate::dialogs::tab_sessions::OpenMode::Replace) = action
            && let Some(question) = self.replace_question()
            && let Some(d) = self.dialogs.tab_sessions()
        {
            d.update(cx, |d, cx| {
                d.ask_replace(*i, question, cx);
                cx.notify();
            });
            return;
        }
        let deleted = match action {
            SessionAction::Delete(i) => Shared::get(cx).session.tab_sessions.get(*i).cloned(),
            _ => None,
        };
        if self.tab_session_action(action.clone(), window, cx) {
            self.close_dialog(window, cx);
        } else if let Some(deleted) = deleted
            && let Some(d) = self.dialogs.tab_sessions()
        {
            d.update(cx, |d, cx| {
                d.set_deleted(Some(deleted));
                cx.notify();
            });
        }
        cx.notify();
    }
}

/// The graphics adapter GPUI renders with (About page): its name and driver, marked when it is a software adapter.
fn renderer_name(window: &Window) -> String {
    let Some(gpu) = window.gpu_specs() else { return String::from("GPUI") };
    let device = [gpu.device_name.as_str(), gpu.driver_name.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let name = if device.is_empty() { String::from("GPUI") } else { format!("GPUI, {device}") };
    if gpu.is_software_emulated { filemar_i18n::tf!("app.software_no_graphics_card", name) } else { name }
}
