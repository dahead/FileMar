//! A plugin's virtual folder in the list (API 0.5 additions): whether it is editable (`VIRTUAL_EDITABLE`: Delete,
//! Cut, Rename and dragging out act on the items' real paths), which reason the plugin is asked with
//! (`PROVIDE_FIRST` the first time this list shows the folder, else `PROVIDE_REFRESH`), the folder's sort, grouping
//! and view for its first show (API 0.9: its level's profile), the plugin's preselection, keeping the user's
//! selection by path over a refresh, and reading the folder again after file operations that touched its items'
//! real paths.

use super::FileList;
use super::level::LevelBatch;
use crate::plugins::virtual_folders;
use crate::shared::Shared;
use filemar_core::listing::group::GroupBy;
use filemar_core::settings::ViewMode;
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{PROVIDE_FIRST, PROVIDE_REFRESH, SORT_DESCENDING};
use gpui::Context;
use std::path::{Path, PathBuf};

/// Plugin folders a list remembers having shown; the oldest is forgotten first.
const SEEN: usize = 64;

#[derive(Default)]
pub(super) struct PluginFolderState {
    /// What the running read listed, until its listing arrives.
    pub next: Option<LevelBatch>,
    /// Items to select once the running read is done – the plugin's preselection, else the selection before a
    /// refresh –: full paths (an entry of a virtual file system by its address).
    pub reselect: Option<Vec<String>>,
    /// How far the plugin is with the running read of a level (`job_progress`).
    pub progress: Option<filemar_plugin_host::client::JobProgress>,
    /// The level's sort, grouping and view of its first show wait for its description (its profile).
    defaults_due: bool,
    /// The shown folder is editable (read when its loading starts).
    editable: bool,
    /// The plugin folders this list showed.
    seen: Vec<PathBuf>,
    /// The title of the button below the plugin's message, and where it was painted last.
    pub button: Option<String>,
    pub button_rect: std::cell::Cell<Option<super::geom::Rect>>,
    /// The icons the shown level's plugin registered (entries name them by id), taken at the start of a paint.
    pub icons: Vec<(String, crate::icons::IconSet)>,
}

/// The view a list shows plugin folder `folder` in when the folder has no view of its own: the plugin's.
pub(super) fn default_view(folder: &Path) -> Option<ViewMode> {
    let view = virtual_folders::info(folder)?.view;
    crate::plugins::act_tabs::view_mode(view)
}

impl FileList {
    /// The shown folder is a virtual one whose items cannot be changed (every virtual folder but a plugin's
    /// editable one).
    pub(super) fn read_only_virtual(&self) -> bool {
        virtual_folder::is_virtual(&self.folder) && !(self.vfolder.editable && self.in_plugin_folder())
    }

    /// Whether new items can go into the shown folder (new folder, paste, links): never into a virtual folder.
    pub fn accepts_new_items(&self) -> bool {
        !self.is_read_only() && !virtual_folder::is_virtual(&self.folder)
    }

    /// Before the folder's loading starts: whether it is editable, and the reason the plugin is asked with (0 for
    /// other folders). A folder counts as shown once its plugin runs (a restored tab may show it before).
    pub(super) fn plugin_reason(&mut self) -> u32 {
        if !self.in_plugin_folder() {
            self.vfolder.editable = false;
            return 0;
        }
        let Some(info) = virtual_folders::info(&self.folder) else {
            self.vfolder.editable = false;
            return PROVIDE_FIRST;
        };
        self.vfolder.editable = info.editable;
        let state = &mut self.vfolder;
        if state.seen.contains(&self.folder) {
            return PROVIDE_REFRESH;
        }
        if state.seen.len() == SEEN {
            state.seen.remove(0);
        }
        state.seen.push(self.folder.clone());
        PROVIDE_FIRST
    }

    /// Showing (or reading again) a plugin folder this list has not shown before: the plugin's sort, grouping and
    /// view for it (the view only while the folder has none of its own).
    pub(super) fn apply_plugin_defaults(&mut self, cx: &mut Context<Self>) {
        if !self.in_plugin_folder() || self.vfolder.seen.contains(&self.folder) {
            return;
        }
        // A level never described may name a profile of its own: its defaults follow its description.
        let described = || self.folder.to_str().and_then(crate::plugins::vfs::levels::get).is_some();
        self.vfolder.defaults_due = self.in_vfs_level() && !described();
        if !self.vfolder.defaults_due {
            self.apply_defaults_now(cx);
        }
    }

    /// The read of a level shown for the first time is done: the defaults of its profile apply now.
    pub(super) fn apply_level_defaults(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.vfolder.defaults_due) && self.in_vfs_level() {
            self.apply_defaults_now(cx);
        }
    }

    fn apply_defaults_now(&mut self, cx: &mut Context<Self>) {
        let Some(info) = virtual_folders::info(&self.folder) else { return };
        if let Some(view) = crate::plugins::act_tabs::view_mode(info.view) {
            self.mode = Shared::get(cx).settings.view_for(&self.folder, self.platform.path_case(), Some(view));
        }
        if !info.sort.is_empty() {
            let descending = info.sort_order == SORT_DESCENDING;
            if let Ok((sort, column)) = crate::plugins::act_tabs::sort_change(&info.plugin, &info.sort, descending, cx)
            {
                self.sort_for_plugin(sort, column, cx);
            }
        }
        if !info.group_by.is_empty() {
            let key = format!("{}{}.{}", crate::plugins::registry::COMMAND_PREFIX, info.plugin, info.group_by);
            if Shared::get(cx).plugins.view.column(&key).is_some_and(|c| c.group) {
                self.set_own_grouping(GroupBy::None, key, cx);
            }
        }
    }

    /// A refresh starts: the selection is kept by the items' full paths, in a virtual file system by their
    /// addresses (names are ambiguous in virtual folders). False when the shown folder is no plugin folder.
    pub(super) fn keep_plugin_selection(&mut self) -> bool {
        if !self.in_plugin_folder() {
            return false;
        }
        let key = |i: u32| match self.entry_path(i as usize) {
            Some(address) => address.to_string_lossy().into_owned(),
            None => self.item_path(i as usize).to_string_lossy().into_owned(),
        };
        self.vfolder.reselect = Some(self.sel.in_order(&self.view).map(key).collect());
        self.reselect = None;
        true
    }

    /// Takes what the running read listed together with its listing (`replace`: a complete reload); the plugin's
    /// preselection replaces the selection to restore.
    pub(super) fn take_plugin_listed(&mut self, replace: bool) {
        let Some(batch) = self.vfolder.next.take() else { return };
        let selected = batch.head.as_ref().map(|h| h.selected.clone()).unwrap_or_default();
        let message = batch.head.as_ref().and_then(|h| h.message.as_ref()).map(|(text, _)| text.clone());
        let plugin = filemar_core::virtual_folder::vfs_level(&self.folder).map(|l| l.plugin.to_owned());
        self.level.take(batch, replace, plugin.as_deref());
        if let Some(text) = message.filter(|_| !self.listing.is_empty()) {
            // Entries are shown: the message goes to the status bar, its button follows as a link.
            self.message = Some((text, false));
        }
        if !selected.is_empty() {
            self.vfolder.reselect = Some(selected);
            self.reselect = None;
        }
    }

    /// A batch of the running read arrived; it waits for its listing.
    pub(super) fn queue_level(&mut self, batch: LevelBatch) {
        match &mut self.vfolder.next {
            Some(next) => {
                next.entries.append(batch.entries);
                if batch.head.is_some() {
                    next.head = batch.head;
                }
            }
            None => self.vfolder.next = Some(batch),
        }
    }

    /// The read is done: selects the paths kept for it (items that are gone are left out).
    pub(super) fn apply_plugin_reselect(&mut self) {
        let Some(keys) = self.vfolder.reselect.take() else { return };
        if !self.in_plugin_folder() {
            return;
        }
        let items: Vec<u32> = if self.in_vfs_level() { self.entries_at(&keys) } else { self.items_at(&keys) };
        self.sel.clear();
        for &item in &items {
            self.sel.set(item, true);
        }
        let first = items.first().copied();
        (self.sel.cursor, self.sel.anchor, self.scroll.to_item) = (first, first, first);
    }

    /// The shown entries of a virtual file system's level with these addresses, in view order. An address is the
    /// level's path, the entry's chain and its id: compared by segments, without building a path per entry.
    pub(super) fn entries_at(&self, addresses: &[String]) -> Vec<u32> {
        let Some(level) = self.folder.to_str() else { return Vec::new() };
        // Id → the chains of the wanted entries with that id.
        let mut wanted: std::collections::HashMap<String, Vec<Vec<String>>> = std::collections::HashMap::new();
        for address in addresses {
            let Some(rest) = address.strip_prefix(level).and_then(|r| r.strip_prefix('/')) else { continue };
            let mut chain = filemar_core::chain::segment_list(rest);
            if let Some(id) = chain.pop() {
                wanted.entry(id).or_default().push(chain);
            }
        }
        let entries = &self.level.entries;
        let is_wanted = |i: usize| {
            let chains = self.entry_id(i).and_then(|id| wanted.get(id))?;
            chains.iter().any(|c| c.iter().map(String::as_str).eq(entries.chain(i))).then_some(())
        };
        self.view.iter().copied().filter(|&i| is_wanted(i as usize).is_some()).collect()
    }

    /// File operations ended that changed `folders`: a shown plugin folder with items there is read again (the
    /// plugin answers with its current items).
    pub fn recheck_plugin_folder(&mut self, folders: &[PathBuf], cx: &mut Context<Self>) {
        if folders.is_empty() || !self.in_plugin_folder() || self.is_unloaded() {
            return;
        }
        let entries = &self.level.entries;
        let real = (0..entries.len()).map(|i| Path::new(self.level.real_path(i))).filter(|p| !p.as_os_str().is_empty());
        if real.into_iter().any(|p| folders.iter().any(|f| p.starts_with(f))) {
            self.refresh(cx);
        }
    }

    /// An item renamed inline in a plugin folder keeps its place under its new name (the plugin does not know the
    /// new path, so a refresh would lose it). False when the shown folder is no plugin folder.
    pub(super) fn rename_in_plugin_folder(&mut self, folder: &Path, old: &str, new: &str) -> bool {
        if !self.in_plugin_folder() {
            return false;
        }
        let from = folder.join(old);
        let entries = &self.level.entries;
        let Some(i) = (0..entries.len()).find(|&i| Path::new(self.level.real_path(i)) == from) else { return true };
        let meta = self.listing.meta(i);
        self.listing.mark_removed(i);
        self.listing.push_str(new, meta);
        let to = folder.join(new).to_string_lossy().into_owned();
        let flags = entries.nodes[i].flags;
        let parts = filemar_plugin_host::client::NodeParts {
            id: &to,
            label: new,
            flags,
            real_is_id: true,
            ..Default::default()
        };
        self.level.entries.push(parts, []);
        let new_i = (self.listing.len() - 1) as u32;
        self.order.retain(|&x| x as usize != i);
        self.order.push(new_i);
        self.sel.resize(self.listing.len());
        self.sel.clear();
        self.sel.set(new_i, true);
        (self.sel.cursor, self.sel.anchor) = (Some(new_i), Some(new_i));
        self.resort();
        true
    }
}
