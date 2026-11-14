//! [`Host`]'s places of API 0.4: navigation pane sections and their entries, virtual folders.

use super::{Error, Host, SidebarEntry, SidebarSection, VirtualFolder, check};
use crate::View;
use crate::abi::{self, FmSidebarEntry, FmSidebarSection, FmStr, FmVirtualFolder};

impl Host {
    /// The plugin's id (from its manifest).
    pub fn plugin_id(&self) -> String {
        self.host_string(self.api.plugin_id)
    }

    /// The path of one of the plugin's virtual folders without a scheme (API 0.4–0.8), with an argument of the
    /// plugin's choice (may be empty): `::Plugin:<plugin id>/<folder id>[/<argument>]`. A folder with a scheme
    /// (API 0.9) names its levels with [`Host::entries_path`] instead.
    pub fn virtual_path(&self, folder: &str, argument: &str) -> String {
        let mut path = format!("{}{}/{folder}", abi::VIRTUAL_PREFIX, self.plugin_id());
        if !argument.is_empty() {
            path.push('/');
            path.push_str(argument);
        }
        path
    }

    /// Adds a section to the navigation pane; it shows while it has entries ([`Host::set_sidebar_entries`]).
    pub fn register_sidebar_section(&self, section: &SidebarSection<'_>) -> Result<(), Error> {
        let raw = FmSidebarSection {
            size: size_of::<FmSidebarSection>(),
            id: FmStr::new(section.id),
            title: FmStr::new(section.title),
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.register_sidebar_section)(self.api.host, &raw) })
    }

    /// Replaces the entries of one of the plugin's navigation pane sections. Callable from any thread.
    pub fn set_sidebar_entries(&self, section: &str, entries: &[SidebarEntry<'_>]) -> Result<(), Error> {
        let raw: Vec<FmSidebarEntry> = entries
            .iter()
            .map(|e| FmSidebarEntry {
                size: size_of::<FmSidebarEntry>(),
                label: FmStr::new(e.label),
                path: FmStr::new(e.path),
                tooltip: FmStr::new(e.tooltip),
                icon: FmStr::new(e.icon),
                color: e.color.light,
                color_dark: e.color.dark,
            })
            .collect();
        // SAFETY: valid table; `raw` and the strings it points to live for the call.
        check(unsafe { (self.api.set_sidebar_entries)(self.api.host, FmStr::new(section), raw.as_ptr(), raw.len()) })
    }

    /// Adds a virtual folder ([`Host::virtual_path`] names it, [`crate::Plugin::provide`] lists it).
    pub fn register_virtual_folder(&self, folder: &VirtualFolder<'_>) -> Result<(), Error> {
        let sort = folder.sort.map(|(column, _)| column.text()).unwrap_or_default();
        let descending = folder.sort.is_some_and(|(_, descending)| descending);
        let raw = FmVirtualFolder {
            size: size_of::<FmVirtualFolder>(),
            id: FmStr::new(folder.id),
            title: FmStr::new(folder.title),
            icon: FmStr::new(folder.icon),
            flags: (if folder.folder_column { abi::VIRTUAL_FOLDER_COLUMN } else { 0 })
                | (if folder.editable { abi::VIRTUAL_EDITABLE } else { 0 })
                | (if folder.cache { abi::VIRTUAL_CACHE } else { 0 }),
            sort: FmStr::new(&sort),
            sort_order: if descending { abi::SORT_DESCENDING } else { abi::SORT_ASCENDING },
            group_by: FmStr::new(folder.group_by),
            view: folder.view.map_or(abi::VIEW_DEFAULT, |v: View| v as u32),
            scheme: FmStr::new(folder.scheme),
            separator: FmStr::new(folder.separator),
            profile: FmStr::new(folder.profile),
        };
        // SAFETY: valid table; `raw` and its strings live for the call.
        check(unsafe { (self.api.register_virtual_folder)(self.api.host, &raw) })
    }
}
