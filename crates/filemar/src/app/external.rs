//! Commands that hand the selection to other programs or places: Open with (the system dialog on Windows, a menu
//! of the applications for the file type elsewhere), Run as administrator, Open in the system file manager, Open
//! in terminal, Create shortcut, the system's own context menu ("Show more options"), custom commands, and copying
//! or moving the selection into another folder (the other half of a split view). Everything that may block runs on
//! a worker.

use super::Root;
use crate::archive::require_local;
use crate::ops;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::copy_path::PathStyle;
use filemar_core::custom_commands::CustomCommand;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::naming::unique_name;
use filemar_core::tf;
use filemar_platform::{AppInfo, AppsFor, LaunchRequest, ParentWindow, RunAs};
use gpui::{Context, Window};
use std::path::{Path, PathBuf};

/// Runs `work` on a worker; an error text it returns is shown in the window's status bar.
pub(super) fn on_worker(name: &str, cx: &mut Context<Root>, work: impl FnOnce() -> Option<String> + Send + 'static) {
    crate::worker::run(cx, name, work, |root, error, cx| {
        if let Some(error) = error.flatten() {
            root.show_message(error, true, cx);
        }
    });
}

/// The start of a custom command's or folder program's `launch` in `dir`.
pub(super) fn launch_request(
    launch: filemar_core::custom_commands::Launch,
    dir: filemar_core::place::LocalPath,
    run_as: RunAs,
) -> LaunchRequest {
    let args = launch.args.into_iter().map(Into::into).collect();
    LaunchRequest { program: launch.program.into(), args, dir: Some(dir), run_as }
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

impl Root {
    /// The one selected file (Open with, Run as administrator).
    fn single_selected_file(&self, cx: &gpui::App) -> Option<PathBuf> {
        let list = self.active_list()?;
        let list = list.read(cx);
        if list.is_read_only() {
            return None;
        }
        match &list.selected_items()[..] {
            [(path, false)] => Some(path.clone()),
            _ => None,
        }
    }

    /// Hears saved changes of server files opened from the active list (`None` for local folders).
    pub(super) fn edit_notify(&self, cx: &gpui::App) -> Option<crate::remote_files::Notify> {
        let list = self.active_list()?;
        let list = list.read(cx);
        list.is_remote().then(|| list.remote_edit_notify())
    }

    /// Open with …: the system's dialog where there is one; otherwise a menu of the applications for the file
    /// type at `at` (default: the pointer), read on a worker the first time.
    pub(super) fn open_with(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.single_selected_file(cx) else {
            // A folder: the programs chosen for folders.
            if let Some(folder) = self.open_with_folder(cx) {
                self.open_folder_with_menu(folder, window, cx);
            }
            return;
        };
        let platform = filemar_platform::current();
        if platform.capabilities().open_with_dialog {
            let notify = self.edit_notify(cx);
            on_worker("open-with", cx, move || {
                let result = crate::remote_files::open_path(&path, notify.as_ref())
                    .and_then(|local| platform.launcher().open_with(&local, None, ParentWindow(0)));
                result.err().map(|e| tf!("common.cannot_open", path.display(), e))
            });
            return;
        }
        // A dialog lists the applications (the context menu shows them as a submenu).
        self.open_open_with(path, window, cx);
    }

    /// Reads the applications for the selected file's type in the background, so the context menu can show them
    /// as a submenu next time.
    pub(super) fn prefetch_open_with(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.single_selected_file(cx) else { return };
        let platform = filemar_platform::current();
        let ext = extension(&path);
        if platform.capabilities().open_with_dialog || self.fops.open_with.contains_key(&ext) {
            return;
        }
        crate::worker::run(
            cx,
            "open-with",
            move || sorted_apps(&path),
            |root, apps, _| {
                if let Some(apps) = apps {
                    root.fops.open_with.insert(ext, apps);
                }
            },
        );
    }

    /// The "Open with" entries for the context menu when the applications are known: a submenu.
    pub(super) fn open_with_submenu(&self, cx: &mut Context<Self>) -> Option<MenuEntry> {
        let path = self.single_selected_file(cx)?;
        let apps = self.fops.open_with.get(&extension(&path))?;
        let entries = app_entries(&path, apps, self.edit_notify(cx), cx.entity());
        Some(MenuEntry::submenu(t("app.open_with"), entries))
    }

    /// Run as administrator / Open in the system file manager.
    pub(super) fn run_as_admin(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.single_selected_file(cx) else { return };
        let platform = filemar_platform::current();
        on_worker("open-external", cx, move || {
            let result = require_local(&path).and_then(|local| match platform.launcher().elevation() {
                Some(elevation) => elevation.run_as_admin(&local, ParentWindow(0)),
                None => Err(filemar_platform::unsupported()),
            });
            result.err().map(|e| tf!("common.cannot_open", path.display(), e))
        });
    }

    /// Opens the shown folder (or the pane's folder) with the system's file manager.
    pub(super) fn open_in_system_file_manager(&mut self, cx: &mut Context<Self>) {
        if let Some(picked) = self.picked(cx) {
            self.open_folder_externally(picked.folder, cx);
        }
    }

    /// Opens `folder` with the system's file manager (on a worker; errors in the status bar).
    pub(super) fn open_folder_externally(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let platform = filemar_platform::current();
        on_worker("open-external", cx, move || {
            let result = require_local(&folder).and_then(|local| platform.launcher().open(&local, ParentWindow(0)));
            result.err().map(|e| tf!("common.cannot_open", folder.display(), e))
        });
    }

    /// Opens the system's terminal in the selected folder (or the pane's), or in the shown one.
    pub(super) fn open_in_terminal(&mut self, cx: &mut Context<Self>) {
        let Some(picked) = self.picked(cx) else { return };
        let dir = match picked.items.as_slice() {
            [(path, true)] => path.clone(),
            _ => picked.folder,
        };
        self.terminal_at(dir, cx);
    }

    /// Opens the system's terminal in `dir`.
    pub(super) fn terminal_at(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let platform = filemar_platform::current();
        on_worker("open-terminal", cx, move || {
            let result = require_local(&dir).and_then(|local| platform.launcher().open_terminal(&local));
            result.err().map(|e| tf!("common.cannot_open_terminal", e))
        });
    }

    /// Creates a shortcut to each selected item in the shown folder (Windows: "name - Shortcut.lnk"; elsewhere a
    /// symbolic link "Link to name"); the list reloads with the first one selected.
    pub(super) fn create_shortcuts(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        let targets = list.selected_items();
        if targets.is_empty() || list.is_read_only() {
            return;
        }
        let dir = list.folder().to_path_buf();
        let platform = filemar_platform::current();
        let lnk = platform.capabilities().shell_links;
        let work = move || {
            let mut created = Vec::new();
            let mut error = None;
            for (target, is_dir) in targets {
                let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let link = if lnk {
                    unique_name(&dir, tf!("common.shortcut_lnk", name), false, "")
                } else {
                    unique_name(&dir, tf!("common.link_to", name), is_dir, "")
                };
                match require_local(&link).and_then(|local| platform.items().create_link(&target, &local)) {
                    Ok(()) => created.push(link),
                    Err(e) => {
                        error = Some(tf!("common.cannot_create_shortcut", name, e));
                        break;
                    }
                }
            }
            (created, error)
        };
        crate::worker::run(cx, "create-link", work, |root, result, cx| {
            let Some((created, error)) = result else { return };
            let paths: Vec<&Path> = created.iter().map(PathBuf::as_path).collect();
            root.reload_selecting(&paths, cx);
            if let Some(error) = error {
                root.show_message(error, true, cx);
            }
        });
    }

    /// The system's context menu for the selection or the pane's row (or the shown folder) at the pointer ("Show
    /// more options", Shift+right click; Windows only). Not inside archives: the system knows nothing of their
    /// items (the command's rule).
    pub(super) fn show_native_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picked) = self.picked(cx) else { return };
        let mut paths: Vec<PathBuf> = picked.items.into_iter().map(|(path, _)| path).collect();
        if paths.is_empty() {
            paths.push(picked.folder);
        }
        self.native_menu_for(&paths, window, cx);
    }

    /// The system's context menu for `paths` at the pointer (Windows only). It runs on a thread of its own; the
    /// window is the owner of what a chosen verb shows (Properties, confirmations).
    pub(super) fn native_menu_for(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let scale = window.scale_factor();
        let at = window.bounds().origin + window.mouse_position();
        let at = ((f32::from(at.x) * scale).round() as i32, (f32::from(at.y) * scale).round() as i32);
        let parent = match super::frame::native_window(window).map(|native| native.window) {
            Some(raw_window_handle::RawWindowHandle::Win32(handle)) => ParentWindow(handle.hwnd.get()),
            _ => ParentWindow::default(),
        };
        let shown = match filemar_platform::ui_thread().native_menu() {
            Some(menu) => menu.show_native_menu(paths, parent, at),
            None => Err(filemar_platform::unsupported()),
        };
        if let Err(e) = shown {
            self.show_message(tf!("app.cannot_show_system_menu", e), true, cx);
        }
    }

    /// The selection as custom command targets (path, is folder).
    fn custom_targets(&self, cx: &gpui::App) -> (Vec<(String, bool)>, String, bool) {
        let Some(list) = self.active_list() else { return (Vec::new(), String::new(), true) };
        let list = list.read(cx);
        let targets =
            list.selected_items().into_iter().map(|(p, dir)| (p.to_string_lossy().into_owned(), dir)).collect();
        (targets, list.folder().to_string_lossy().into_owned(), list.is_read_only())
    }

    /// Whether `command` can run on the selection (or the shown folder). Asked for every custom button whenever
    /// the command bar is built: the names say all it needs (folder or file, extension), no paths are made.
    pub(super) fn custom_applies(&self, command: &CustomCommand, cx: &gpui::App) -> bool {
        let Some(list) = self.active_list() else { return false };
        let list = list.read(cx);
        if !list.has_local_items() {
            return false;
        }
        let items: Vec<(&str, bool)> = list.selected_names().collect();
        command.applies_to(&items, PathStyle::native())
    }

    /// Runs custom command `index` on the selection; errors show in the status bar.
    pub fn run_custom_command(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(command) = Shared::get(cx).settings.custom_commands.get(index).cloned() else { return };
        if !self.custom_applies(&command, cx) {
            self.show_message(tf!("app.does_not_apply_selection", command.name), true, cx);
            return;
        }
        let (targets, folder, _) = self.custom_targets(cx);
        let items: Vec<(&str, bool)> = targets.iter().map(|(p, d)| (p.as_str(), *d)).collect();
        let env = |var: &str| std::env::var(var).ok();
        let launches = command.launches(&items, &folder, PathStyle::native(), &env);
        let platform = filemar_platform::current();
        let name = command.name.clone();
        let run_as = if command.run_as_admin { RunAs::Admin } else { RunAs::Normal };
        on_worker("custom-command", cx, move || {
            for launch in launches {
                let result = require_local(Path::new(&launch.working_dir))
                    .and_then(|dir| platform.launcher().launch(&launch_request(launch, dir, run_as)));
                if let Err(e) = result {
                    return Some(tf!("app.cannot_run", name, e));
                }
            }
            None
        });
    }

    /// Copies or moves the selection into `target` (Copy / Move to the second list; the dual pane passes its
    /// folder). Items inside a ZIP file can only be copied.
    pub fn transfer_selection_to(&mut self, kind: OpKind, target: PathBuf, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        // A compare view's items are real files: moved like any others.
        let (paths, read_only) = (list.selected_paths(), !list.items_removable());
        self.transfer_paths_to(kind, paths, read_only, target, cx);
    }

    /// Copies or moves `paths` into `target`; from a read-only folder (an archive) they are extracted first and
    /// only copied. Nothing happens for a target that cannot take items (a virtual folder, inside an archive).
    pub(super) fn transfer_paths_to(
        &mut self,
        kind: OpKind,
        paths: Vec<PathBuf>,
        read_only: bool,
        target: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || !crate::drop::takes_items(&target) {
            return;
        }
        if read_only {
            if kind == OpKind::Copy {
                // Extracted first, then copied (like a drop of ZIP items).
                let items = paths;
                let work = move || crate::archive::materialize(&items).map_err(|e| e.to_string());
                crate::worker::run(cx, "zip-copy", work, |root, result, cx| match result {
                    None => {}
                    Some(Ok(paths)) => {
                        let paths = paths.into_iter().map(PathBuf::from).collect();
                        ops::start(OpKind::Copy, paths, Some(target), &root.id, cx);
                    }
                    Some(Err(e)) => root.show_message(tf!("common.cannot_extract_archive", e), true, cx),
                });
            } else {
                let text = match crate::commands::Command::get(crate::commands::Cmd::Copy).shortcut_label(cx) {
                    Some(keys) => tf!("app.archive_items_copy_key", keys),
                    None => t("app.archive_items_copy").to_owned(),
                };
                self.show_message(text, false, cx);
            }
            return;
        }
        ops::start(kind, paths, Some(target), &self.id, cx);
    }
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
        return vec![MenuEntry::note(t("common.no_application_file_type"))];
    }
    apps.iter()
        .map(|app| {
            let label = if app.is_default { tf!("common.default", app.name) } else { app.name.clone() };
            let (path, app, root, notify) = (path.to_path_buf(), app.clone(), root.clone(), notify.clone());
            MenuEntry::item(label, move |_, cx| {
                let (path, app, notify) = (path.clone(), app.clone(), notify.clone());
                root.update(cx, |_, cx| {
                    on_worker("open-with", cx, move || {
                        let result = crate::remote_files::open_path(&path, notify.as_ref())
                            .and_then(|local| platform.launcher().open_with(&local, Some(&app), ParentWindow(0)));
                        result.err().map(|e| tf!("common.cannot_open", path.display(), e))
                    })
                });
            })
        })
        .collect()
}
