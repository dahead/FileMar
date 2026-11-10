//! What a window tells plugins and does for them (API 0.3): its lists and tabs for queries, and the actions that
//! act on its lists – navigate, select, refresh, open.

use super::Root;
use crate::shared::Shared;
use filemar_plugin_api::abi::{
    NAV_NEW_TAB, NAV_NEW_WINDOW, NAV_SECOND, PANE_SECOND, PANE_TAB, TAB_KIND_FOLDER, TAB_KIND_TERMINAL, VIEW_DEFAULT,
};
use filemar_plugin_host::client::{ListInfo, TabInfo, WindowInfo};
use gpui::{App, Context, Window};
use std::path::PathBuf;

impl Root {
    /// The state of a list (`PANE_ACTIVE`, `PANE_SECOND`) for a plugin; `None` when there is no such list.
    pub fn plugin_list(&self, which: u32, cx: &App) -> Option<ListInfo> {
        let second = which == PANE_SECOND || self.second_has_focus();
        let list = if which == PANE_SECOND { self.second.as_ref()?.list.clone() } else { self.active_list()? };
        let mut info = list.read(cx).plugin_list_info();
        (info.window, info.tab) = (self.id.clone(), self.tabs.active_tab().id);
        info.pane = if second { PANE_SECOND } else { PANE_TAB };
        Some(info)
    }

    /// The window and its tabs for a plugin (`focused`: it is the window the user works in).
    pub fn plugin_window(&self, focused: bool, cx: &App) -> WindowInfo {
        let active = self.tabs.active_tab().id;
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
                // The group id and the view are filled by work package 5 (`docs/plugin-api-0.5-plan.md`).
                group_id: 0,
                view: VIEW_DEFAULT,
                kind: if t.terms.shell_tab { TAB_KIND_TERMINAL } else { TAB_KIND_FOLDER },
            })
            .collect();
        let second_folder =
            self.second.as_ref().map(|s| s.list.read(cx).folder().to_string_lossy().into_owned()).unwrap_or_default();
        WindowInfo { id: self.id.clone(), focused, tabs, second_folder }
    }

    /// Shows `path` for a plugin (`NAV_*`), selecting `select` there.
    pub fn plugin_navigate(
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

    /// Selects `names` in the list commands act on, if it shows `folder` (empty: whatever it shows); the number of
    /// matched items, `None` when there is no list or it shows another folder.
    pub fn plugin_select(
        &mut self,
        folder: &str,
        names: &[String],
        focus: &str,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let list = self.active_list()?;
        list.update(cx, |l, cx| {
            (folder.is_empty() || l.folder() == std::path::Path::new(folder))
                .then(|| l.select_names(names, (!focus.is_empty()).then_some(focus), cx))
        })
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

    /// Opens `path` for a plugin: a folder in the list commands act on, a file with its application.
    pub fn plugin_open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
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
