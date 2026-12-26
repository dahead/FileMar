//! The window part that hands items to other programs: Open with (the system dialog on Windows, a menu of the
//! applications for the file type elsewhere, the programs chosen for folders), Run as administrator, Open in the
//! system file manager, Open in terminal, Create shortcut, the system's own context menu ("Show more options") and
//! custom commands. [`ItemActions`] keeps the applications read for each file type; everything that may block runs
//! on a worker, and an error it reports shows in the status bar.

use super::Root;
use super::dialog;
use super::dialog::{Ask, Kind};
use super::item_actions;
use super::menus;
use super::part::{CommandTarget, MenuRequest, WinCx, WinRead, WindowRequest};
use crate::action_error::{Action, ActionError, Cause};
use crate::app_state::settings_store::SettingsStore;
use crate::archive::require_local;
use crate::commands::Cmd;
use crate::dialogs::DialogEvent;
use crate::prefs::Page;
use crate::widgets::context_press::ContextPress;
use crate::widgets::dialog_size::DialogSize;
use filemar_core::copy_path::PathStyle;
use filemar_core::custom_commands::CustomCommand;
use filemar_core::custom_commands::CustomCommandId;
use filemar_fs::listing::{Ext, FileType};
use filemar_fs::path::{Item, Place};
use filemar_i18n::{t, tf};
use filemar_platform::{AppInfo, AppsFor, LaunchRequest, ParentWindow, PhysicalPoint, RunAs};
use filemar_ui_base::notice::Notice;
use gpui::{App, AppContext as _, Context, Window};
use gpui_popup_menu::{MenuEntry, MenuItem, Submenu, SubmenuKey};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The part: the applications for "Open with" by file type (read on a worker the first time), the address
/// connected last.
pub(super) struct ItemActions {
    open_with: HashMap<FileType, Vec<AppInfo>>,
    /// The address of the last "Connect to server" (per window).
    server: String,
    /// The saved search dialog's size, kept while the window is open.
    saved_search_size: DialogSize,
}

impl Default for ItemActions {
    fn default() -> Self {
        ItemActions {
            open_with: HashMap::new(),
            server: String::new(),
            saved_search_size: crate::dialogs::saved_search::initial_size(),
        }
    }
}

impl ItemActions {
    /// The saved search dialog's size as it closed last.
    pub(super) fn saved_search_size(&self) -> DialogSize {
        self.saved_search_size
    }

    pub(super) fn set_saved_search_size(&mut self, size: DialogSize) {
        self.saved_search_size = size;
    }

    /// The address of the last "Connect to server".
    pub(super) fn last_server(&self) -> &str {
        &self.server
    }

    pub(super) fn set_last_server(&mut self, address: String) {
        self.server = address;
    }

    /// The "Open with" submenu of the selected file where the system has no dialog of its own: the applications for
    /// its type; the first time for a type a note while they are read on a worker, and the open menu gets them when
    /// they are there. `None` with the system's dialog or without one selected file (the menu has the command then).
    pub(super) fn open_with_submenu(
        &self,
        read: WinRead<'_>,
        window: &Window,
        cx: &mut Context<Root>,
    ) -> Option<MenuEntry> {
        if filemar_platform::current().capabilities().open_with_dialog {
            return None;
        }
        let path = single_selected_file(read, cx)?;
        let ty = file_type(&path);
        let notify = edit_notify(read, cx);
        if let Some(apps) = self.open_with.get(&ty) {
            return Some(Submenu::new(t("app.open_with"), app_entries(&path, apps, notify, cx.entity())).into());
        }
        let key = SubmenuKey::new();
        let file = path.clone();
        filemar_ui_base::worker::run_in(
            window,
            cx,
            "open-with",
            move || sorted_apps(&file),
            move |root, apps, window, cx| {
                let Some(apps) = apps else { return };
                let entries = app_entries(&path, &apps, notify, cx.entity());
                root.with_part(at, window, cx, |items, _| items.open_with.insert(ty, apps));
                root.with_part(menus::at, window, cx, |m, wcx| m.replace_submenu(key, entries, wcx.cx));
            },
        );
        let finding = vec![MenuItem::note(t("app.finding_applications")).into()];
        Some(Submenu::keyed(t("app.open_with"), key, finding).into())
    }

    /// Open with …: the system's dialog where there is one; otherwise a dialog listing the applications for the
    /// file type; for a folder the programs chosen for folders as a popup menu.
    fn open_with(wcx: &mut WinCx<'_, '_>) {
        let Some(path) = single_selected_file(wcx.read, wcx.cx) else {
            if let Some(folder) = open_with_folder(wcx.read, wcx.cx) {
                let entries = folder_open_with_entries(&folder, wcx.cx);
                let fallback = gpui::point(gpui::px(32.0), gpui::px(120.0));
                let pane = wcx.read.active_pane();
                let at = pane.and_then(|p| p.read(wcx.cx).shown(wcx.cx).context_anchor()).unwrap_or(fallback);
                let about = super::context_menu::list_subject(wcx.read, wcx.cx);
                wcx.request(WindowRequest::Menu(MenuRequest::Context(entries, ContextPress { at, about })));
            }
            return;
        };
        let platform = filemar_platform::current();
        if platform.capabilities().open_with_dialog {
            let notify = edit_notify(wcx.read, wcx.cx);
            let item = crate::archive::item_location(&path);
            on_worker("open-with", wcx.cx, move || {
                let result = crate::remote_files::open_local(item.as_ref(), notify.as_ref())
                    .map_err(Cause::from)
                    .and_then(|local| Ok(platform.launcher().open_with(&local, None, None)?));
                result.map_err(|e| Action::Open(path).failed(e))
            });
            return;
        }
        // Where the system has no dialog of its own, the user chooses the application here.
        let notify = edit_notify(wcx.read, wcx.cx);
        let dialog = wcx.cx.new(|cx| crate::dialogs::open_with::OpenWith::new(path, notify, cx));
        let close =
            |_: &mut ItemActions, _: &DialogEvent, wcx: &mut WinCx<'_, '_>| wcx.request(WindowRequest::CloseDialog);
        let ask = Ask::new(dialog, Kind::Other, true, |_| Some(DialogEvent::Close), item_actions::at, close);
        wcx.request(WindowRequest::Dialog(ask));
    }

    fn run_as_admin(read: WinRead<'_>, cx: &mut Context<Root>) {
        let Some(path) = single_selected_file(read, cx) else { return };
        let platform = filemar_platform::current();
        on_worker("open-external", cx, move || {
            let result = require_local(&path).and_then(|local| match platform.launcher().elevation() {
                Some(elevation) => elevation.run_as_admin(&local, None),
                None => Err(filemar_platform::unsupported()),
            });
            result.map_err(|e| Action::Open(path).failed(e))
        });
    }

    /// Opens the picked folder with the system's file manager.
    fn open_in_system_file_manager(read: WinRead<'_>, cx: &mut Context<Root>) {
        let Some(folder) = read.targets(cx).and_then(|t| t.folder) else { return };
        let platform = filemar_platform::current();
        on_worker("open-external", cx, move || {
            let local = crate::archive::require_local_folder(Some(&folder));
            let result = local.and_then(|local| platform.launcher().open(&local, None));
            result.map_err(|e| Action::OpenFolder(folder).failed(e))
        });
    }

    /// Opens the system's terminal in the selected folder (or the pane's), or in the shown one.
    fn open_in_terminal(read: WinRead<'_>, cx: &mut Context<Root>) {
        let Some(targets) = read.targets(cx) else { return };
        let dir = match targets.items.as_slice() {
            [one] if one.is_folder() => require_local(&one.path),
            _ => crate::archive::require_local_folder(targets.folder.as_ref()),
        };
        let platform = filemar_platform::current();
        on_worker("open-terminal", cx, move || {
            let result = dir.and_then(|local| platform.launcher().open_terminal(&local));
            result.map_err(|e| Action::OpenTerminal.failed(e))
        });
    }

    /// Creates a shortcut to each selected item in the shown folder (Windows: "name - Shortcut.lnk"; elsewhere a
    /// symbolic link "Link to name"); the list reloads with the first one selected.
    fn create_shortcuts(read: WinRead<'_>, cx: &mut Context<Root>) {
        let Some(pane) = read.active_pane() else { return };
        let list = pane.read(cx).shown(cx);
        let targets = list.targets().items;
        if targets.is_empty() || !list.place_is(Place::takes_items) {
            return;
        }
        let dir = list.folder().to_path_buf();
        let platform = filemar_platform::current();
        let kind = platform.capabilities().shortcut;
        let work = move || {
            let mut created = Vec::new();
            let mut error = None;
            for target in targets {
                let link = kind.free_path(&dir, &target);
                match require_local(&link).and_then(|local| platform.items().create_link(&target.path, &local)) {
                    Ok(()) => created.push(link),
                    Err(e) => {
                        error = Some(Action::CreateShortcut(target.name().into_owned()).failed(e));
                        break;
                    }
                }
            }
            (created, error)
        };
        filemar_ui_base::worker::run(cx, "create-link", work, |root, result, cx| {
            let Some((created, error)) = result else { return };
            let paths: Vec<&Path> = created.iter().map(PathBuf::as_path).collect();
            let lists = root.win_read().all_lists();
            super::file_ops::reload_selecting(&paths, &lists, cx);
            if let Some(error) = error {
                root.show_message(Notice::failure(error), cx);
            }
        });
    }

    /// The system's context menu for the selection or the pane's row (or the shown folder) at the pointer ("Show
    /// more options", Shift+right click; Windows and macOS). Not inside archives: the system knows nothing of their
    /// items (the command's rule).
    pub(super) fn show_native_menu(wcx: &mut WinCx<'_, '_>) {
        let Some(targets) = wcx.read.targets(wcx.cx) else { return };
        let mut paths = targets.paths();
        if paths.is_empty() {
            paths.extend(targets.folder.map(|f| f.to_path()));
        }
        if let Err(error) = native_menu_for(&paths, wcx.window) {
            wcx.request(WindowRequest::Message(Notice::failure(error)));
        }
    }
}

/// Whether `cmd` waits while a question of the file operations is open: handing items to other programs does, the
/// sync pairs, the tags, the saved searches and the servers do not.
pub(super) fn waits_for_ops(cmd: Cmd) -> bool {
    matches!(
        cmd,
        Cmd::OpenWith
            | Cmd::RunAsAdmin
            | Cmd::ShowMoreOptions
            | Cmd::OpenInSystemFileManager
            | Cmd::OpenInTerminal
            | Cmd::CreateShortcut
    )
}

impl CommandTarget for ItemActions {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::OpenWith => Self::open_with(wcx),
            Cmd::RunAsAdmin => Self::run_as_admin(wcx.read, wcx.cx),
            Cmd::ShowMoreOptions => Self::show_native_menu(wcx),
            Cmd::OpenInSystemFileManager => Self::open_in_system_file_manager(wcx.read, wcx.cx),
            Cmd::OpenInTerminal => Self::open_in_terminal(wcx.read, wcx.cx),
            Cmd::CreateShortcut => Self::create_shortcuts(wcx.read, wcx.cx),
            Cmd::NewSyncPair => super::sync::new_pair(wcx),
            Cmd::SyncNow => super::sync::sync_shown(wcx),
            Cmd::ToggleTag(slot) => super::tagging::toggle_tag_at(slot, wcx),
            Cmd::NewTag => super::tagging::edit_tag(None, wcx),
            Cmd::NewSavedSearch | Cmd::EditSavedSearch | Cmd::DeleteSavedSearch => {
                super::saved_searches::run_saved_search(cmd, self.saved_search_size, wcx)
            }
            Cmd::ConnectToServer => self.connect_server(None, wcx),
            Cmd::DisconnectServer => Self::disconnect(wcx),
            Cmd::ScanFolder => Self::scan_folder(wcx),
            _ => return,
        }
        wcx.request(WindowRequest::Notify);
    }

    /// The sync pairs and saved searches, and the rules over the active list's selection (the item rules of
    /// the `items` module follow in the window for the rest).
    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        if let Some(on) = super::sync::sync_enabled(cmd, read, cx)
            .or_else(|| super::saved_searches::saved_search_enabled(cmd, read, cx))
        {
            return Some(on);
        }
        let list = read.active_list()?;
        let l = list.read(cx);
        // On a server: no tools that need the files on this computer.
        let (ro, local) = (!l.place_is(Place::takes_items), l.place_is(Place::items_local));
        Some(match cmd {
            Cmd::ToggleTag(slot) => {
                let tags = SettingsStore::read(cx).list.tags.as_ref().map_or(0, |l| l.len());
                l.has_selection() && l.tags_writable() && slot.index() < tags
            }
            Cmd::RunAsAdmin => l.selected_count() == 1 && l.selection_summary().folders == 0 && local,
            // A file, or a folder: the selected one or the shown one.
            Cmd::OpenWith if !local && !ro => l.selected_count() == 1 && l.selection_summary().folders == 0,
            Cmd::OpenWith => l.selected_count() <= 1 && !ro,
            Cmd::CreateShortcut => l.has_selection() && local,
            // Only a folder on this computer: no server, no archive, no virtual place.
            Cmd::ScanFolder => super::scan::scan_root(read, cx).is_some(),
            _ => return None,
        })
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

/// Runs `work` on a worker; an error it returns is shown in the window's status bar.
pub(super) fn on_worker<E: std::error::Error + Send + Sync + 'static>(
    name: &str,
    cx: &mut Context<Root>,
    work: impl FnOnce() -> Result<(), E> + Send + 'static,
) {
    filemar_ui_base::worker::run(cx, name, work, |root, result, cx| {
        if let Some(Err(error)) = result {
            root.show_message(Notice::failure(error), cx);
        }
    });
}

/// The start of a custom command's or folder program's `launch` in `dir`.
pub(super) fn launch_request(
    launch: filemar_core::program::Launch,
    dir: filemar_fs::path::LocalPath,
    run_as: RunAs,
) -> LaunchRequest {
    let args = launch.args.into_iter().map(Into::into).collect();
    LaunchRequest { program: launch.program.into(), args, dir: Some(dir), run_as }
}

/// The type of the selected file `path`, the key of its applications.
fn file_type(path: &Path) -> FileType {
    FileType::File(Ext::of_path(path))
}

/// The one selected file (Open with, Run as administrator).
fn single_selected_file(read: WinRead<'_>, cx: &App) -> Option<PathBuf> {
    let pane = read.active_pane()?;
    let list = pane.read(cx).shown(cx);
    if !list.items_place().is_some_and(|place| place.takes_items()) {
        return None;
    }
    match &list.targets().items[..] {
        [one] if !one.is_folder() => Some(one.path.clone()),
        _ => None,
    }
}

/// Hears saved changes of server files opened from the active list (`None` for local folders).
pub(super) fn edit_notify(read: WinRead<'_>, cx: &App) -> Option<crate::remote_files::Notify> {
    let pane = read.active_pane()?;
    let list = pane.read(cx).shown(cx);
    list.items_place().is_some_and(|place| place.is_remote()).then(|| list.remote_edit_notify())
}

/// The selected folder when exactly one item is selected and it is a folder; the shown folder while nothing is
/// selected (`None` in a read-only folder and for any other selection).
pub(super) fn open_with_folder(read: WinRead<'_>, cx: &App) -> Option<PathBuf> {
    let pane = read.active_pane()?;
    let list = pane.read(cx).shown(cx);
    if !list.items_place().is_some_and(|place| place.items_local()) {
        return None;
    }
    match &list.targets().items[..] {
        [] => Some(list.folder().to_path_buf()),
        [one] if one.is_folder() => Some(one.path.clone()),
        _ => None,
    }
}

/// "Open with ▸" for `folder`: the programs chosen in Settings → Files and folders (other file managers, terminals,
/// editors), then "Choose programs …" (that settings page).
pub(super) fn folder_open_with_menu(folder: &Path, cx: &mut Context<Root>) -> MenuEntry {
    Submenu::new(t("app.open_with"), folder_open_with_entries(folder, cx)).into()
}

/// The entries of [`folder_open_with_menu`]: the programs chosen for folders, then "Choose programs…".
fn folder_open_with_entries(folder: &Path, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let entity = cx.entity();
    let mut entries: Vec<MenuEntry> = SettingsStore::read(cx)
        .tools
        .folder_apps
        .iter()
        .enumerate()
        .filter_map(|(i, app)| Some((i, app.menu_name()?)))
        .map(|(i, name)| {
            let (entity, folder) = (entity.clone(), folder.to_path_buf());
            MenuItem::new(name.to_owned(), move |_, cx| entity.update(cx, |_, cx| open_folder_with(i, &folder, cx)))
                .into()
        })
        .collect();
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    entries.push(
        MenuItem::new(t("app.choose_programs"), move |window, cx| {
            entity.update(cx, |root, cx| {
                root.with_part(dialog::at, window, cx, |d, wcx| d.open_settings(Page::Files, wcx))
            });
        })
        .into(),
    );
    entries
}

/// Starts folder program `index` in `folder` (on a worker; errors in the status bar).
fn open_folder_with(index: usize, folder: &Path, cx: &mut Context<Root>) {
    let Some(app) = SettingsStore::read(cx).tools.folder_apps.get(index).cloned() else { return };
    let env = |var: &str| std::env::var(var).ok();
    let platform = filemar_platform::current();
    let name = app.name.clone();
    let launch = require_local(folder).map(|folder| app.launch(&folder, PathStyle::native(), &env));
    on_worker("open-folder-with", cx, move || {
        let result = match launch {
            Ok(Some(launch)) => {
                let dir = launch.working_dir.clone();
                platform.launcher().launch(&launch_request(launch, dir, RunAs::Normal)).map(drop)
            }
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        result.map_err(|e| Action::Run(name).failed(e))
    });
}

/// The system's context menu for `paths` at the pointer (Windows, macOS). It opens after this returned; the window is
/// the owner of what a chosen verb shows (Properties, confirmations).
fn native_menu_for(paths: &[PathBuf], window: &mut Window) -> Result<(), ActionError> {
    let scale = window.scale_factor();
    let at = window.bounds().origin + window.mouse_position();
    let at = PhysicalPoint { x: (f32::from(at.x) * scale).round() as i32, y: (f32::from(at.y) * scale).round() as i32 };
    let parent = super::frame::native_window(window).as_ref().and_then(ParentWindow::of);
    let shown = match filemar_platform::ui_thread().native_menu() {
        Some(menu) => menu.show_native_menu(paths, parent, at),
        None => Err(filemar_platform::unsupported()),
    };
    shown.map_err(|e| Action::ShowSystemMenu.failed(e))
}

/// Whether `command` can run on the selection (or the shown folder). Asked for every custom button whenever the
/// command bar is built: the names say all it needs (folder or file, extension), no paths are made.
pub(super) fn custom_applies(read: WinRead<'_>, command: &CustomCommand, cx: &App) -> bool {
    let Some(pane) = read.active_pane() else { return false };
    let list = pane.read(cx).shown(cx);
    if !list.items_place().is_some_and(|place| place.items_local()) {
        return false;
    }
    let types: Vec<FileType> = match list.has_view_targets() {
        true => list.targets().items.iter().map(Item::file_type).collect(),
        false => list.selected_types().collect(),
    };
    command.applies_to(&types)
}

/// Runs custom command `id` on the selection (on a worker); an error shows in the status bar. A command removed
/// meanwhile does nothing.
pub(super) fn run_custom_command(id: CustomCommandId, wcx: &mut WinCx<'_, '_>) {
    if let Some(error) = run_custom(wcx.read, id, wcx.cx) {
        wcx.request(WindowRequest::Message(Notice::error(error)));
    }
}

/// The error text when custom command `id` does not apply to the selection or cannot start.
fn run_custom(read: WinRead<'_>, id: CustomCommandId, cx: &mut Context<Root>) -> Option<String> {
    let command = SettingsStore::read(cx).tools.custom_commands.iter().find(|c| c.id == id).cloned()?;
    if !custom_applies(read, &command, cx) {
        return Some(tf!("app.does_not_apply_selection", command.name));
    }
    let pane = read.active_pane()?;
    let (items, folder) = {
        let list = pane.read(cx).shown(cx);
        let targets = list.targets();
        (targets.items, targets.folder?.local_folder()?.clone())
    };
    let env = |var: &str| std::env::var(var).ok();
    let launches = command.launches(&items, &folder, PathStyle::native(), &env);
    let platform = filemar_platform::current();
    let (name, run_as) = (command.name.clone(), command.run_as);
    on_worker("custom-command", cx, move || {
        for launch in launches {
            let dir = launch.working_dir.clone();
            if let Err(e) = platform.launcher().launch(&launch_request(launch, dir, run_as)) {
                return Err(Action::Run(name).failed(e));
            }
        }
        Ok(())
    });
    None
}

/// The applications for `path` (a local file, else a server's file known by its name), the default one first.
fn sorted_apps(path: &Path) -> Vec<AppInfo> {
    let launcher = filemar_platform::current().launcher();
    let mut apps = match crate::archive::local_path(path) {
        Some(local) => launcher.apps_for(AppsFor::Local(&local)),
        None => launcher.apps_for(AppsFor::Named(path.file_name().unwrap_or_default())),
    };
    apps.sort_by_key(|a| (!a.is_default, a.name.to_lowercase()));
    apps
}

/// Menu entries that open `path` with one of `apps`.
fn app_entries(
    path: &Path,
    apps: &[AppInfo],
    notify: Option<crate::remote_files::Notify>,
    root: gpui::Entity<Root>,
) -> Vec<MenuEntry> {
    let platform = filemar_platform::current();
    if apps.is_empty() {
        return vec![MenuItem::note(t("common.no_application_file_type")).into()];
    }
    apps.iter()
        .map(|app| {
            let label = if app.is_default { tf!("common.default", app.name) } else { app.name.clone() };
            let (path, app, root, notify) = (path.to_path_buf(), app.clone(), root.clone(), notify.clone());
            MenuItem::new(label, move |_, cx| {
                let (path, app, notify) = (path.clone(), app.clone(), notify.clone());
                let item = crate::archive::item_location(&path);
                root.update(cx, |_, cx| {
                    on_worker("open-with", cx, move || {
                        let result = crate::remote_files::open_local(item.as_ref(), notify.as_ref())
                            .map_err(Cause::from)
                            .and_then(|local| Ok(platform.launcher().open_with(&local, Some(&app), None)?));
                        result.map_err(|e| Action::Open(path).failed(e))
                    })
                });
            })
            .into()
        })
        .collect()
}

pub(super) use super::actions::items_at as at;
