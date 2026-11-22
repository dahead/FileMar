//! Navigation of the active tab: back, forward (one step or several from the history menus, opened by a right click
//! or by holding the button), up, go to a folder, open in a new tab or window, and the actions of the navigation bar
//! and pane.

use super::Root;
use crate::nav::NavAction;
use crate::shared::Shared;
use crate::sidebar::SideAction;
use crate::widgets::menu::MenuEntry;
use filemar_core::places::{Favorite, Favorites as _};
use gpui::{BorrowAppContext as _, Context, Pixels, Point, Window};
use std::path::PathBuf;

/// Entries shown in the history and recent folders menus.
const MENU_FOLDERS: usize = 15;

impl Root {
    /// Shows `path` in the active tab (recorded in its history).
    pub fn go(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // A shell tab has no list: its shell changes folder.
        if self.shell_tab_go(path.clone(), cx) {
            return;
        }
        // The jobs view becomes a folder tab (its list is made before the next frame).
        if self.tabs.active_tab().is_jobs() {
            let case = Shared::get(cx).platform.path_case();
            let tab = self.tabs.active_tab_mut();
            tab.history.navigated(&tab.path.to_string_lossy(), &path.to_string_lossy(), case);
            self.show_in_tab(self.tabs.active, path);
            cx.notify();
            return;
        }
        if let Some(list) = self.tabs.active_list().cloned() {
            list.update(cx, |l, cx| l.navigate(path, cx));
        }
    }

    pub fn go_up(&mut self, cx: &mut Context<Self>) {
        if let Some(list) = self.active_list() {
            list.update(cx, |l, cx| l.go_up(cx));
        }
    }

    /// `steps` steps back (`true`) or forward in the active tab's history.
    pub fn history_jump(&mut self, back: bool, steps: usize, cx: &mut Context<Self>) {
        let tab = self.tabs.active_tab_mut();
        let mut current = tab.path.to_string_lossy().into_owned();
        let mut target = None;
        for _ in 0..steps.max(1) {
            let next = if back { tab.history.go_back(&current) } else { tab.history.go_forward(&current) };
            let Some(next) = next else { break };
            current = next.clone();
            target = Some(next);
        }
        let Some(target) = target else { return };
        let target = PathBuf::from(target);
        // Into or out of the jobs view: the tab swaps its list for the view or back.
        if tab.is_jobs() || filemar_core::virtual_folder::is_jobs(&target) {
            self.show_in_tab(self.tabs.active, target);
            self.tabs.changed = true;
            cx.notify();
            return;
        }
        tab.path = target;
        let (path, list) = (tab.path.clone(), tab.list.clone());
        if let Some(list) = list {
            list.update(cx, |l, cx| l.show_folder(path, cx));
        }
        self.tabs.changed = true;
        cx.notify();
    }

    /// Tab `index` shows `path` from scratch: its list or jobs view goes, the right one is made before the next
    /// frame (`Root::ensure_list`).
    fn show_in_tab(&mut self, index: usize, path: PathBuf) {
        let tab = &mut self.tabs.tabs[index];
        let id = tab.id;
        (tab.path, tab.list, tab.jobs) = (path, None, None);
        self.list_subs.retain(|(tab, _)| *tab != id);
        self.refocus |= index == self.tabs.active;
    }

    /// Shows the jobs view: the window's tab that shows it, else a new tab.
    pub fn show_jobs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = match self.tabs.tabs.iter().position(|t| t.is_jobs()) {
            Some(index) => index,
            None => {
                let path = PathBuf::from(filemar_core::virtual_folder::JOBS);
                self.tabs.open(path, None, None, true)
            }
        };
        self.activate_tab(index, window, cx);
    }

    /// Opens `path` in a new tab where the setting `new_tab_position` says (right of the active one: in its group),
    /// in the background.
    pub fn open_in_new_tab(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let group = self.tabs.active_tab().group.clone();
        self.tabs.open(path, None, group, false);
        cx.notify();
    }

    pub(super) fn nav_action(&mut self, action: NavAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            NavAction::Back => self.history_jump(true, 1, cx),
            NavAction::Forward => self.history_jump(false, 1, cx),
            NavAction::HistoryJump(back, steps) => self.history_jump(back, steps, cx),
            NavAction::Up => self.go_up(cx),
            NavAction::Refresh => {
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, cx| l.refresh(cx));
                }
            }
            NavAction::Go(path) => self.go(path, cx),
            NavAction::GoNewTab(path) => self.open_in_new_tab(path, cx),
        }
        self.focus_list(window, cx);
        cx.notify();
    }

    pub(super) fn side_action(&mut self, action: SideAction, window: &mut Window, cx: &mut Context<Self>) {
        let case = Shared::get(cx).platform.path_case();
        let settings = |cx: &mut Context<Self>, f: &dyn Fn(&mut filemar_core::settings::Settings)| {
            cx.update_global::<Shared, _>(|s, _| {
                f(&mut s.settings);
                s.save_settings();
            });
        };
        match action {
            // A volume that is not mounted is mounted, then shown.
            SideAction::Go(path) if filemar_core::virtual_folder::mount_device(&path).is_some() => {
                let device = filemar_core::virtual_folder::mount_device(&path).unwrap_or_default().to_owned();
                self.volume_op(super::volumes::VolumeOp::Mount(device), cx);
            }
            // A remembered server that is not connected: "Connect to server" with its address and user.
            SideAction::Go(path) if filemar_core::virtual_folder::remembered_server(&path).is_some() => {
                let address = filemar_core::virtual_folder::remembered_server(&path).unwrap_or_default().to_owned();
                let servers = &Shared::get(cx).settings.cloud.servers;
                let user = servers.iter().find(|s| s.address == address).map(|s| s.user.clone()).unwrap_or_default();
                if !self.connect_remembered(&address, &user, window, cx) {
                    self.open_connect_server(Some((address, user)), window, cx);
                }
            }
            SideAction::ConnectServer(address, user) => {
                if !self.connect_remembered(&address, &user, window, cx) {
                    self.open_connect_server(Some((address, user)), window, cx);
                }
            }
            SideAction::ForgetServer(address) => settings(cx, &|s| s.cloud.forget_server(&address)),
            SideAction::SyncPair(id) => self.sync_pair_now(&id, cx),
            SideAction::EditPair(id) => self.open_sync_pair(Some(&id), None, window, cx),
            SideAction::RemovePair(id) => self.confirm_remove_pair(&id, window, cx),
            SideAction::NewPair => self.open_sync_pair(None, None, window, cx),
            // A location the network monitor knows to be unreachable shows a message instead of waiting for it.
            SideAction::Go(path) if Shared::get(cx).network.unreachable(&path) => {
                let name = path.to_string_lossy().into_owned();
                self.show_message(filemar_core::tf!("nav.not_reachable_right_now", name), true, cx);
                Shared::get(cx).network.check_now();
            }
            SideAction::Go(path) => {
                self.go(path, cx);
                self.focus_list(window, cx);
            }
            SideAction::GoNewTab(path) => self.open_in_new_tab(path, cx),
            SideAction::NewWindow(path) => self.open_new_window(&path, cx),
            SideAction::AddFavorite(path) => settings(cx, &|s| {
                s.favorites.add(Favorite::new(&path.to_string_lossy(), false), case);
            }),
            // Among the sections the pane shows (empty ones are not there).
            SideAction::MoveSection(section, delta) => {
                let present: Vec<_> =
                    crate::sidebar::Section::ALL.into_iter().filter(|&s| self.chrome.sidebar.has_section(s)).collect();
                settings(cx, &|s| {
                    s.sidebar_sections.move_among(section, delta, &|x| present.contains(&x));
                });
            }
            SideAction::HideSection(section, hidden) => settings(cx, &|s| {
                s.sidebar_sections.set_hidden(section, hidden);
            }),
            SideAction::Manage(section) => {
                if let Some((page, heading)) = crate::prefs::Page::managing(section) {
                    self.open_settings_at(page, Some(heading), window, cx);
                }
            }
            SideAction::RemoveFavorite(path) => settings(cx, &|s| {
                s.favorites.remove_path(&path.to_string_lossy(), case);
            }),
            // Opened like a double click in a list (on a worker; errors in the status bar).
            SideAction::OpenFile(path) => {
                if let Some(list) = self.active_list() {
                    list.read(cx).open_files(vec![path]);
                }
            }
            SideAction::ShowInFolder(path) => {
                if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
                    self.go(folder.to_path_buf(), cx);
                    if let Some(list) = self.active_list() {
                        let name = name.to_string_lossy().into_owned();
                        list.update(cx, |l, _| l.reselect_names(vec![name]));
                    }
                    self.focus_list(window, cx);
                }
            }
            // On a worker, then the monitor checks again; an error goes to the status bar.
            SideAction::Reconnect(path, remote) => {
                let shared = Shared::get(cx);
                shared.network.connect(shared.platform, path, Some(remote));
            }
            SideAction::Disconnect(path) if super::remote_connect::disconnect(&path) => {}
            SideAction::Disconnect(path) => {
                let shared = Shared::get(cx);
                shared.network.connect(shared.platform, path, None);
            }
            SideAction::HideCloud(id) => settings(cx, &|s| s.cloud.set_account_hidden(&id, true)),
            SideAction::RefreshCloud => Shared::get(cx).network.refresh_cloud(),
        }
        cx.notify();
    }

    /// The back (`true`) or forward button is pressed: held for `metrics::LONG_PRESS`, it opens its history menu
    /// below the bar at `x` (the release then is no click, and releasing over an entry chooses it).
    pub(super) fn hold_start(&mut self, back: bool, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        use crate::theme::metrics as m;
        self.chrome.nav.held = false;
        let at = gpui::point(x - gpui::px(8.0), gpui::px(m::TITLE_BAR_HEIGHT + m::NAV_BAR_HEIGHT - 4.0));
        self.chrome.nav.hold = Some(cx.spawn_in(window, async move |root, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs_f32(m::LONG_PRESS)).await;
            let _ = root.update_in(cx, |root, window, cx| {
                root.chrome.nav.hold = None;
                root.chrome.nav.held = true;
                root.open_history_menu(back, at, true, window, cx);
            });
        }));
    }

    /// The press on back or forward ended before its history menu opened.
    pub(super) fn hold_end(&mut self) {
        self.chrome.nav.hold = None;
    }

    /// The press on back or forward opened its history menu: its click is swallowed (once).
    pub(super) fn hold_consumed(&mut self) -> bool {
        std::mem::take(&mut self.chrome.nav.held)
    }

    /// The history menu of the back (`true`) or forward button: the nearest folder first; `held`: opened by holding
    /// the button, so releasing over an entry chooses it.
    pub(super) fn open_history_menu(
        &mut self,
        back: bool,
        at: Point<Pixels>,
        held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let history = &self.tabs.active_tab().history;
        let list = if back { &history.back } else { &history.forward };
        let weak = cx.weak_entity();
        let entries: Vec<MenuEntry> = list
            .iter()
            .rev()
            .take(MENU_FOLDERS)
            .enumerate()
            .map(|(k, path)| {
                let weak = weak.clone();
                let label = crate::tabs::folder_title(std::path::Path::new(path)).into_owned();
                MenuEntry::item(label, move |window, cx| {
                    let _ =
                        weak.update(cx, |root, cx| root.nav_action(NavAction::HistoryJump(back, k + 1), window, cx));
                })
                .shortcut(Some(path.clone()))
            })
            .collect();
        if entries.is_empty() {
            return;
        }
        self.open_menu(entries, at, window, cx);
        if let (true, Some((menu, _, _))) = (held, &self.menu) {
            menu.update(cx, |menu, _| menu.choose_on_release());
        }
    }

    /// The recent folders drop-down at the right end of the address bar (Alt+Down).
    pub(super) fn open_recent_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let shared = Shared::get(cx);
        let case = shared.platform.path_case();
        let current = self.tabs.active_tab().path.to_string_lossy().into_owned();
        let recent: Vec<String> =
            shared.session.recent_folders.menu(&current, MENU_FOLDERS, case).map(str::to_owned).collect();
        let weak = cx.weak_entity();
        let mut entries = vec![MenuEntry::note(filemar_core::i18n::t("common.recent_folders"))];
        if recent.is_empty() {
            entries.push(MenuEntry::note(filemar_core::i18n::t("nav.no_other_folders_visited")));
        }
        entries.push(MenuEntry::Separator);
        for path in recent {
            let (go, new_tab) = (weak.clone(), weak.clone());
            let (a, b) = (PathBuf::from(&path), PathBuf::from(&path));
            entries.push(
                MenuEntry::item(path, move |window, cx| {
                    let _ = go.update(cx, |root, cx| root.nav_action(NavAction::Go(a.clone()), window, cx));
                })
                .on_middle(move |window, cx| {
                    let _ = new_tab.update(cx, |root, cx| root.nav_action(NavAction::GoNewTab(b.clone()), window, cx));
                }),
            );
        }
        self.open_menu(entries, at, window, cx);
        if let Some((menu, _, _)) = &self.menu {
            menu.update(cx, |menu, _| menu.set_size(gpui::px(320.0), Some(gpui::px(480.0))));
        }
    }
}
