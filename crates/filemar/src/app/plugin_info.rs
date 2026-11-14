//! What a window tells plugins and does for them (API 0.3): its tabs for queries (its lists:
//! `plugin_targets.rs`), and the actions that act on its lists – navigate, refresh, open (selecting: `plugins/select.rs`).

use super::Root;
use crate::plugins::targets::view_code;
use crate::shared::Shared;
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{
    NAV_CURRENT, NAV_NEW_TAB, NAV_NEW_WINDOW, NAV_SECOND, TAB_KIND_FILE, TAB_KIND_FOLDER, TAB_KIND_TERMINAL,
    TAB_KIND_VIRTUAL,
};
use filemar_plugin_host::client::{TabInfo, WindowInfo};
use gpui::{App, Context, Window};
use std::path::PathBuf;

impl Root {
    /// The window and its tabs for a plugin (`focused`: it is the window the user works in).
    pub fn plugin_window(&self, focused: bool, cx: &App) -> WindowInfo {
        let active = self.tabs.active_tab().id;
        let default_view = Shared::get(cx).settings.default_view;
        let tabs = self
            .tabs
            .tabs
            .iter()
            .map(|t| TabInfo {
                id: t.id,
                title: t.title(cx).into_owned(),
                folder: if t.terms.shell_tab { String::new() } else { t.path.to_string_lossy().into_owned() },
                group: t
                    .group
                    .as_ref()
                    .and_then(|g| self.tabs.groups.iter().find(|x| x.id == *g))
                    .map(|g| g.name.clone())
                    .unwrap_or_default(),
                active: t.id == active,
                pinned: t.pinned,
                group_id: t.group.as_deref().map_or(0, crate::tabs::bar::chip_key),
                view: view_code(t.list.as_ref().map_or(t.view.unwrap_or(default_view), |l| l.read(cx).mode())),
                kind: if t.terms.shell_tab {
                    TAB_KIND_TERMINAL
                } else if t.is_file() {
                    TAB_KIND_FILE
                } else if virtual_folder::is_trash(&t.path) || virtual_folder::plugin_folder(&t.path).is_some() {
                    TAB_KIND_VIRTUAL
                } else {
                    TAB_KIND_FOLDER
                },
            })
            .collect();
        let second_folder =
            self.second.as_ref().map(|s| s.list.read(cx).folder().to_string_lossy().into_owned()).unwrap_or_default();
        WindowInfo { id: self.id.clone(), focused, tabs, second_folder }
    }

    /// Shows `path` for a plugin (`NAV_*`), selecting `select` there. A file that a plugin shows in a tab of its own
    /// opens in that tab (API 0.8; `NAV_CURRENT` / `NAV_NEW_TAB`, like a file path typed into the address bar).
    pub fn plugin_navigate(
        &mut self,
        path: PathBuf,
        target: u32,
        select: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A node: its plugin says whether it is a container (shown in a list) or holds contents (its own tab).
        let node = filemar_core::virtual_folder::vfs_level(&path).is_some_and(|level| !level.argument.is_empty());
        let viewer = matches!(target, NAV_CURRENT | NAV_NEW_TAB)
            && (node || crate::plugins::providers::has_viewer(&crate::plugins::providers::ext_of(&path)));
        if viewer {
            // Whether it is a file is found out on a worker (the path may be on a slow drive, the plugin slow).
            let (tx, rx) = futures::channel::oneshot::channel();
            let probe = path.clone();
            let _ = std::thread::Builder::new().name("plugin-navigate".into()).spawn(move || {
                let file = match node {
                    true => {
                        crate::plugins::vfs::stream::node(&probe, &|| false).is_ok_and(|(stat, _)| !stat.is_container())
                    }
                    false => crate::nav::file_target(&probe).is_some(),
                };
                let _ = tx.send(file);
            });
            cx.spawn_in(window, async move |root, cx| {
                let file = rx.await.unwrap_or(false);
                let _ = root.update_in(cx, |root, window, cx| match file {
                    true => root.open_file_tab(path, window, cx),
                    false => root.navigate_for_plugin(path, target, select, window, cx),
                });
            })
            .detach();
            return;
        }
        self.navigate_for_plugin(path, target, select, window, cx);
    }

    fn navigate_for_plugin(
        &mut self,
        path: PathBuf,
        target: u32,
        select: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let select = (!select.is_empty()).then_some(select);
        match target {
            NAV_NEW_TAB => {
                let group = self.tabs.active_tab().group.clone();
                let index = self.tabs.open(path, None, group, false);
                self.tabs.tabs[index].pending_select = select;
                self.activate_tab(index, window, cx);
            }
            NAV_NEW_WINDOW => self.open_new_window(&path, cx),
            NAV_SECOND => {
                if self.second.is_none() {
                    self.open_second(path.clone(), window, cx);
                    self.chrome.dual_pane.visible = true;
                }
                if let Some(second) = &self.second {
                    let list = second.list.clone();
                    list.update(cx, |l, cx| {
                        l.navigate(path, cx);
                        l.reselect_names(select.into_iter().collect());
                    });
                }
            }
            _ => {
                self.go(path, cx);
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, _| l.reselect_names(select.into_iter().collect()));
                }
            }
        }
        cx.notify();
    }

    /// Reads the lists showing `folder` again (empty: the list commands act on).
    pub fn plugin_refresh(&mut self, folder: &str, cx: &mut Context<Self>) {
        if folder.is_empty() {
            if let Some(list) = self.active_list() {
                list.update(cx, |l, cx| l.refresh(cx));
            }
        } else {
            self.refresh_folders(&[PathBuf::from(folder)], cx);
        }
    }

    /// Reads the lists of this window showing a folder `wanted` accepts again (plugins' virtual folders).
    pub fn refresh_lists_where(&mut self, wanted: &dyn Fn(&std::path::Path) -> bool, cx: &mut Context<Self>) {
        for list in self.all_lists() {
            if wanted(list.read(cx).folder()) {
                list.update(cx, |l, cx| l.refresh(cx));
            }
        }
    }

    /// Opens `path` for a plugin: a folder in the list commands act on, a file with its application; a plugin's
    /// container is shown there too, any other node is activated.
    pub fn plugin_open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if filemar_core::virtual_folder::vfs_level(&path).is_some() {
            return self.open_node(path, window, cx);
        }
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        crate::dialogs::spawn_worker("plugin open", move || {
            let dir = path.is_dir();
            let result = if dir {
                Ok(())
            } else {
                platform.open(&path, filemar_platform::ParentWindow(0)).map_err(|e| e.to_string())
            };
            let _ = tx.send((path, dir, result));
        });
        cx.spawn(async move |root, cx| {
            let Ok((path, dir, result)) = rx.await else { return };
            let _ = root.update(cx, |root, cx| match result {
                Ok(()) if dir => root.go(path, cx),
                Ok(()) => {}
                Err(e) => root.show_message(filemar_core::tf!("Cannot open “{}”: {}", path.display(), e), true, cx),
            });
        })
        .detach();
    }
}
