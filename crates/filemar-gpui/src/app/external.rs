//! Commands that hand the selection to other programs or places: Open with (the system dialog on Windows, a menu
//! of the applications for the file type elsewhere), Run as administrator, Open in the system file manager, Open
//! in terminal, Create shortcut, the system's own context menu ("Show more options"), custom commands, and copying
//! or moving the selection into another folder (the second list). Everything that may block runs on a worker.

use super::Root;
use crate::ops;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::copy_path::PathStyle;
use filemar_core::custom_commands::CustomCommand;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::naming::unique_name;
use filemar_core::tf;
use filemar_platform::{AppInfo, ParentWindow};
use gpui::{Context, Pixels, Point, Window};
use std::path::{Path, PathBuf};

/// Runs `work` on a worker; an error text it returns is shown in the window's status bar.
fn on_worker(name: &str, cx: &mut Context<Root>, work: impl FnOnce() -> Option<String> + Send + 'static) {
    let (tx, rx) = futures::channel::oneshot::channel();
    let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
        if let Some(error) = work() {
            let _ = tx.send(error);
        }
    });
    cx.spawn(async move |root, cx| {
        if let Ok(error) = rx.await {
            let _ = root.update(cx, |root, cx| root.show_message(error, true, cx));
        }
    })
    .detach();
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

    /// Open with …: the system's dialog where there is one; otherwise a menu of the applications for the file
    /// type at `at` (default: the pointer), read on a worker the first time.
    pub(super) fn open_with(&mut self, at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.single_selected_file(cx) else { return };
        let platform = Shared::get(cx).platform;
        if platform.capabilities().open_with_dialog {
            on_worker("open-with", cx, move || {
                let result = platform.open_with(&path, None, ParentWindow(0));
                result.err().map(|e| tf!("Cannot open “{}”: {}", path.display(), e))
            });
            return;
        }
        let at = at.unwrap_or_else(|| window.mouse_position());
        if let Some(apps) = self.fops.open_with.get(&extension(&path)) {
            let entries = app_entries(&path, apps, platform, cx.entity());
            // Deferred: chosen from a menu, that menu closes after this (and would take the new one with it).
            cx.defer_in(window, move |root, window, cx| root.open_menu(entries, at, window, cx));
            return;
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        let file = path.clone();
        let _ = std::thread::Builder::new().name("open-with".into()).spawn(move || {
            let _ = tx.send(sorted_apps(platform, &file));
        });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(apps) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| {
                root.fops.open_with.insert(extension(&path), apps);
                root.open_with(Some(at), window, cx);
            });
        })
        .detach();
    }

    /// Reads the applications for the selected file's type in the background, so the context menu can show them
    /// as a submenu next time.
    pub(super) fn prefetch_open_with(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.single_selected_file(cx) else { return };
        let platform = Shared::get(cx).platform;
        let ext = extension(&path);
        if platform.capabilities().open_with_dialog || self.fops.open_with.contains_key(&ext) {
            return;
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("open-with".into()).spawn(move || {
            let _ = tx.send(sorted_apps(platform, &path));
        });
        cx.spawn(async move |root, cx| {
            if let Ok(apps) = rx.await {
                let _ = root.update(cx, |root, _| root.fops.open_with.insert(ext, apps));
            }
        })
        .detach();
    }

    /// The "Open with" entries for the context menu when the applications are known: a submenu.
    pub(super) fn open_with_submenu(&self, cx: &mut Context<Self>) -> Option<MenuEntry> {
        let path = self.single_selected_file(cx)?;
        let apps = self.fops.open_with.get(&extension(&path))?;
        let platform = Shared::get(cx).platform;
        let label = crate::commands::Command::get(crate::commands::Cmd::OpenWith).text();
        Some(MenuEntry::Submenu { label: label.into(), entries: app_entries(&path, apps, platform, cx.entity()) })
    }

    /// Run as administrator / Open in the system file manager.
    pub(super) fn run_as_admin(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.single_selected_file(cx) else { return };
        let platform = Shared::get(cx).platform;
        on_worker("open-external", cx, move || {
            let result = platform.run_as_admin(&path, ParentWindow(0));
            result.err().map(|e| tf!("Cannot open “{}”: {}", path.display(), e))
        });
    }

    pub(super) fn open_in_system_file_manager(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        if list.is_read_only() {
            return;
        }
        let folder = list.folder().to_path_buf();
        let platform = Shared::get(cx).platform;
        on_worker("open-external", cx, move || {
            let result = platform.open(&folder, ParentWindow(0));
            result.err().map(|e| tf!("Cannot open “{}”: {}", folder.display(), e))
        });
    }

    /// Opens the system's terminal in the selected folder, or in the shown one.
    pub(super) fn open_in_terminal(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        if list.is_read_only() {
            return;
        }
        let dir = match &list.selected_items()[..] {
            [(path, true)] => path.clone(),
            _ => list.folder().to_path_buf(),
        };
        let platform = Shared::get(cx).platform;
        on_worker("open-terminal", cx, move || {
            platform.open_terminal(&dir).err().map(|e| tf!("Cannot open a terminal: {}", e))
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
        let platform = Shared::get(cx).platform;
        let lnk = platform.capabilities().shell_links;
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("create-link".into()).spawn(move || {
            let mut created = Vec::new();
            let mut error = None;
            for (target, is_dir) in targets {
                let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let link = if lnk {
                    unique_name(&dir, &tf!("{} - Shortcut.lnk", name), false, "")
                } else {
                    unique_name(&dir, &tf!("Link to {}", name), is_dir, "")
                };
                match platform.create_link(&target, &link) {
                    Ok(()) => created.push(link),
                    Err(e) => {
                        error = Some(tf!("Cannot create a shortcut to “{}”: {}", name, e));
                        break;
                    }
                }
            }
            let _ = tx.send((created, error));
        });
        cx.spawn(async move |root, cx| {
            let Ok((created, error)) = rx.await else { return };
            let _ = root.update(cx, |root, cx| {
                let paths: Vec<&Path> = created.iter().map(PathBuf::as_path).collect();
                root.reload_selecting(&paths, cx);
                if let Some(error) = error {
                    root.show_message(error, true, cx);
                }
            });
        })
        .detach();
    }

    /// The system's context menu for the selection (or the shown folder) at the pointer ("Show more options",
    /// Shift+right click; Windows only).
    pub(super) fn show_native_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let mut paths = list.read(cx).selected_paths();
        if paths.is_empty() {
            paths.push(list.read(cx).folder().to_path_buf());
        }
        let scale = window.scale_factor();
        let at = window.bounds().origin + window.mouse_position();
        let at = ((f32::from(at.x) * scale).round() as i32, (f32::from(at.y) * scale).round() as i32);
        let platform = Shared::get(cx).platform;
        if let Err(e) = platform.show_native_menu(&paths, ParentWindow::default(), at) {
            self.show_message(tf!("Cannot show the system menu: {}", e), true, cx);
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

    /// Whether `command` can run on the selection (or the shown folder).
    pub(super) fn custom_applies(&self, command: &CustomCommand, cx: &gpui::App) -> bool {
        let (targets, _, read_only) = self.custom_targets(cx);
        let items: Vec<(&str, bool)> = targets.iter().map(|(p, d)| (p.as_str(), *d)).collect();
        !read_only && command.applies_to(&items, PathStyle::native())
    }

    /// Runs custom command `index` on the selection; errors show in the status bar.
    pub fn run_custom_command(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(command) = Shared::get(cx).settings.custom_commands.get(index).cloned() else { return };
        if !self.custom_applies(&command, cx) {
            self.show_message(tf!("“{}” does not apply to the selection.", command.name), true, cx);
            return;
        }
        let (targets, folder, _) = self.custom_targets(cx);
        let items: Vec<(&str, bool)> = targets.iter().map(|(p, d)| (p.as_str(), *d)).collect();
        let env = |var: &str| std::env::var(var).ok();
        let launches = command.launches(&items, &folder, PathStyle::native(), &env);
        let platform = Shared::get(cx).platform;
        let (name, elevated) = (command.name.clone(), command.run_as_admin);
        on_worker("custom-command", cx, move || {
            for launch in launches {
                let dir = Path::new(&launch.working_dir);
                if let Err(e) = platform.launch(&launch.program, &launch.args, dir, elevated) {
                    return Some(tf!("Cannot run “{}”: {}", name, e));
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
        let paths = list.selected_paths();
        if paths.is_empty() || crate::archive::in_zip(&target) {
            return;
        }
        if list.is_read_only() {
            if kind == OpKind::Copy {
                // Extracted first, then copied (like a drop of ZIP items).
                let items = paths;
                let (tx, rx) = futures::channel::oneshot::channel();
                let _ = std::thread::Builder::new().name("zip-copy".into()).spawn(move || {
                    let _ = tx.send(crate::archive::materialize(&items).map_err(|e| e.to_string()));
                });
                cx.spawn(async move |root, cx| {
                    let Ok(result) = rx.await else { return };
                    let _ = root.update(cx, |root, cx| match result {
                        Ok(paths) => ops::start(OpKind::Copy, paths, Some(target), &root.id, cx),
                        Err(e) => root.show_message(tf!("Cannot extract from the ZIP file: {}", e), true, cx),
                    });
                })
                .detach();
            } else {
                self.show_message(t("Items in a ZIP file: copy them (Ctrl+C) or use Extract.").into(), false, cx);
            }
            return;
        }
        ops::start(kind, paths, Some(target), &self.id, cx);
    }

    /// The folder of the second list (dual pane), the target of Copy / Move to the second list. The dual pane is
    /// ported elsewhere; until it is connected there is none.
    pub(super) fn second_list_folder(&self, _cx: &gpui::App) -> Option<PathBuf> {
        None
    }
}

/// The applications for `path`, the default one first.
fn sorted_apps(platform: &'static dyn filemar_platform::Platform, path: &Path) -> Vec<AppInfo> {
    let mut apps = platform.apps_for(path);
    apps.sort_by_key(|a| (!a.is_default, a.name.to_lowercase()));
    apps
}

/// Menu entries that open `path` with one of `apps`.
fn app_entries(
    path: &Path,
    apps: &[AppInfo],
    platform: &'static dyn filemar_platform::Platform,
    root: gpui::Entity<Root>,
) -> Vec<MenuEntry> {
    if apps.is_empty() {
        return vec![MenuEntry::item(t("No application for this file type was found."), |_, _| {}).enabled(false)];
    }
    apps.iter()
        .map(|app| {
            let label = if app.is_default { tf!("{} (default)", app.name) } else { app.name.clone() };
            let (path, app, root) = (path.to_path_buf(), app.clone(), root.clone());
            MenuEntry::item(label, move |_, cx| {
                let (path, app) = (path.clone(), app.clone());
                root.update(cx, |_, cx| {
                    on_worker("open-with", cx, move || {
                        let result = platform.open_with(&path, Some(&app), ParentWindow(0));
                        result.err().map(|e| tf!("Cannot open “{}”: {}", path.display(), e))
                    })
                });
            })
        })
        .collect()
}
