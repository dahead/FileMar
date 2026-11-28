//! "Open with ▸" for folders: the programs chosen in Settings → Files and folders (other file managers, terminals,
//! editors), then "Choose programs …" (that settings page). In the context menu of a folder and of free space, and
//! as a popup menu when File → "Open with …" runs on a selected folder.

use super::Root;
use crate::prefs::Page;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::copy_path::PathStyle;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_platform::RunAs;
use gpui::{Context, Window};
use std::path::{Path, PathBuf};

impl Root {
    /// The selected folder when exactly one item is selected and it is a folder; the shown folder while nothing is
    /// selected (`None` in a read-only folder and for any other selection).
    pub(super) fn open_with_folder(&self, cx: &gpui::App) -> Option<PathBuf> {
        let list = self.active_list()?;
        let list = list.read(cx);
        if !list.has_local_items() {
            return None;
        }
        match &list.selected_items()[..] {
            [] => Some(list.folder().to_path_buf()),
            [(path, true)] => Some(path.clone()),
            _ => None,
        }
    }

    /// "Open with ▸" for `folder`.
    pub(super) fn folder_open_with_menu(&self, folder: &Path, cx: &mut Context<Self>) -> MenuEntry {
        let entity = cx.entity();
        let mut entries: Vec<MenuEntry> = Shared::get(cx)
            .settings
            .folder_apps
            .iter()
            .enumerate()
            .filter(|(_, app)| !app.program.trim().is_empty())
            .map(|(i, app)| {
                let (entity, folder) = (entity.clone(), folder.to_path_buf());
                let name = if app.name.trim().is_empty() { app.program.clone() } else { app.name.clone() };
                MenuEntry::item(name, move |_, cx| entity.update(cx, |root, cx| root.open_folder_with(i, &folder, cx)))
            })
            .collect();
        if !entries.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        entries.push(MenuEntry::item(t("app.choose_programs"), move |window, cx| {
            entity.update(cx, |root, cx| root.open_settings(Page::Files, window, cx));
        }));
        MenuEntry::submenu(t("app.open_with"), entries)
    }

    /// File → "Open with …" on a folder: the programs as a popup menu under the cursor row.
    pub(super) fn open_folder_with_menu(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let MenuEntry::Submenu { entries, .. } = self.folder_open_with_menu(&folder, cx) else { return };
        let fallback = gpui::point(gpui::px(32.0), gpui::px(120.0));
        let at = self.active_list().and_then(|l| l.read(cx).context_anchor()).unwrap_or(fallback);
        self.open_menu(entries, at, window, cx);
    }

    /// Starts folder program `index` in `folder` (on a worker; errors in the status bar).
    fn open_folder_with(&mut self, index: usize, folder: &Path, cx: &mut Context<Self>) {
        let Some(app) = Shared::get(cx).settings.folder_apps.get(index).cloned() else { return };
        let folder_text = folder.to_string_lossy().into_owned();
        let env = |var: &str| std::env::var(var).ok();
        let Some(launch) = app.launch(&folder_text, PathStyle::native(), &env) else { return };
        let platform = filemar_platform::current();
        let name = app.name;
        super::external::on_worker("open-folder-with", cx, move || {
            let result = crate::archive::require_local(Path::new(&launch.working_dir)).and_then(|dir| {
                platform.launcher().launch(&super::external::launch_request(launch, dir, RunAs::Normal))
            });
            result.err().map(|e| tf!("app.cannot_run", name, e))
        });
    }
}
