//! [`Host`]'s registrations of API 0.9 that say one thing each: a menu entry for one place, a menu of the plugin's
//! own, a provider of one kind, the drives an icon stands for, and a navigation pane section that shows the children of a node.

use super::{DriveKinds, Error, Host, MenuBarMenu, check, strs};
use crate::abi::{
    FmDriveMenuItem, FmFileMenuItem, FmFileTypes, FmMenuBarItem, FmMenuEntry, FmNodeMenuItem, FmNodeSection,
    FmPreviewProvider, FmPropertiesProvider, FmStr, FmStrList,
};
use crate::{Address, Menu, MenuEntry};

/// Where a context menu entry of API 0.9 appears, with what that place needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPlace<'a> {
    /// Selected files: only when every one has one of these extensions (no dot); empty: all files.
    Files(&'a [&'a str]),
    /// Selected folders.
    Folders,
    /// The background of a folder (nothing selected).
    Background,
    /// Drives of these kinds ([`DriveKinds::NONE`]: every drive).
    Drives(DriveKinds),
    /// Navigation pane entries that are neither drives nor the plugin's nodes.
    Sidebar,
    /// The plugin's own nodes of these node types, in lists and in the navigation pane; empty: every node.
    Nodes(&'a [&'a str]),
    /// A menu of the menu bar.
    MenuBar(MenuBarMenu),
    /// The drop-down of a button: the entry's `parent` names the button's menu or one nested in it.
    Dropdown,
}

/// The files a provider of API 0.9 answers for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileTypes<'a> {
    /// The provider's id: the requests name it.
    pub id: &'a str,
    /// Extensions without the dot; empty: every file.
    pub extensions: &'a [&'a str],
}

impl Host {
    /// Registers a menu entry that runs one of the plugin's commands in `place`, in the submenu its `parent` names.
    pub fn register_menu_entry(&self, entry: &MenuEntry<'_>, place: MenuPlace<'_>) -> Result<(), Error> {
        let (api, id, command) = (&self.api, FmStr::new(entry.id), FmStr::new(entry.command));
        let parent = FmStr::new(entry.parent);
        let entry = FmMenuEntry { size: size_of::<FmMenuEntry>(), id, command, parent };
        // SAFETY (all calls below): valid table; the struct, its lists and their strings live for the call.
        check(match place {
            MenuPlace::Files(extensions) => {
                let extensions = strs(extensions);
                let size = size_of::<FmFileMenuItem>();
                let raw = FmFileMenuItem { size, id, command, extensions: FmStrList::new(&extensions), parent };
                unsafe { (api.register_file_menu_item)(api.host, &raw) }
            }
            MenuPlace::Folders => unsafe { (api.register_folder_menu_item)(api.host, &entry) },
            MenuPlace::Background => unsafe { (api.register_background_menu_item)(api.host, &entry) },
            MenuPlace::Sidebar => unsafe { (api.register_sidebar_menu_item)(api.host, &entry) },
            MenuPlace::Drives(kinds) => {
                let size = size_of::<FmDriveMenuItem>();
                let raw = FmDriveMenuItem { size, id, command, drive_kinds: kinds.0, parent };
                unsafe { (api.register_drive_menu_item)(api.host, &raw) }
            }
            MenuPlace::Nodes(node_types) => {
                let node_types = strs(node_types);
                let size = size_of::<FmNodeMenuItem>();
                let raw = FmNodeMenuItem { size, id, command, node_types: FmStrList::new(&node_types), parent };
                unsafe { (api.register_node_menu_item)(api.host, &raw) }
            }
            MenuPlace::MenuBar(menu) => {
                let raw = FmMenuBarItem { size: size_of::<FmMenuBarItem>(), id, command, menu: menu as u32, parent };
                unsafe { (api.register_menu_bar_item)(api.host, &raw) }
            }
            MenuPlace::Dropdown => unsafe { (api.register_dropdown_item)(api.host, &entry) },
        })
    }

    /// Registers a menu of the plugin's own: a submenu shown where entries name it as their parent, or a button's
    /// drop-down. Its parent must be registered.
    pub fn register_menu(&self, menu: &Menu<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the struct and its strings live for the call.
        check(unsafe { (self.api.register_menu)(self.api.host, &menu.to_abi()) })
    }

    /// Registers a provider of the icons of file types ([`crate::Plugin::icon`]).
    pub fn register_icon_provider(&self, types: &FileTypes<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the struct, its list and their strings live for the call.
        types.with_raw(|raw| check(unsafe { (self.api.register_icon_provider)(self.api.host, raw) }))
    }

    /// Registers a provider of thumbnails ([`crate::Plugin::thumbnail`]).
    pub fn register_thumbnail_provider(&self, types: &FileTypes<'_>) -> Result<(), Error> {
        // SAFETY: as `register_icon_provider`.
        types.with_raw(|raw| check(unsafe { (self.api.register_thumbnail_provider)(self.api.host, raw) }))
    }

    /// Registers a provider of what a file's own tab shows ([`crate::Plugin::viewer`], [`crate::Plugin::save`]).
    pub fn register_viewer_provider(&self, types: &FileTypes<'_>) -> Result<(), Error> {
        // SAFETY: as `register_icon_provider`.
        types.with_raw(|raw| check(unsafe { (self.api.register_viewer_provider)(self.api.host, raw) }))
    }

    /// Registers a provider of previews ([`crate::Plugin::preview`]); `folders`: also for folders.
    pub fn register_preview_provider(&self, types: &FileTypes<'_>, folders: bool) -> Result<(), Error> {
        let extensions = strs(types.extensions);
        let raw = FmPreviewProvider {
            size: size_of::<FmPreviewProvider>(),
            id: FmStr::new(types.id),
            extensions: FmStrList::new(&extensions),
            folders: u32::from(folders),
        };
        // SAFETY: as `register_icon_provider`.
        check(unsafe { (self.api.register_preview_provider)(self.api.host, &raw) })
    }

    /// Registers a provider of a section of the Properties dialog headed `title` ([`crate::Plugin::properties`]);
    /// `folders`: also for folders.
    pub fn register_properties_provider(&self, types: &FileTypes<'_>, title: &str, folders: bool) -> Result<(), Error> {
        let extensions = strs(types.extensions);
        let raw = FmPropertiesProvider {
            size: size_of::<FmPropertiesProvider>(),
            id: FmStr::new(types.id),
            title: FmStr::new(title),
            extensions: FmStrList::new(&extensions),
            folders: u32::from(folders),
        };
        // SAFETY: as `register_icon_provider`.
        check(unsafe { (self.api.register_properties_provider)(self.api.host, &raw) })
    }

    /// Shows the drives of the kinds `drives` with the registered icon `icon` in the navigation pane and This PC;
    /// [`DriveKinds::NONE`]: the icon stands for no drives any more.
    pub fn set_drive_icon(&self, icon: &str, drives: DriveKinds) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.set_drive_icon)(self.api.host, FmStr::new(icon), drives.0) })
    }

    /// Registers a section of the navigation pane, headed `title`, that shows the children of `node` – a root of
    /// the plugin or a container below it. filemar asks for them ([`crate::Plugin::children`]);
    /// [`Host::nodes_changed`] for the node updates the section.
    pub fn register_node_section(&self, id: &str, title: &str, node: &Address) -> Result<(), Error> {
        let chain: Vec<FmStr> = node.chain.iter().map(|c| FmStr::new(c)).collect();
        let node = crate::abi::FmAddress {
            size: size_of::<crate::abi::FmAddress>(),
            root: FmStr::new(&node.root),
            chain: FmStrList::new(&chain),
        };
        let raw =
            FmNodeSection { size: size_of::<FmNodeSection>(), id: FmStr::new(id), title: FmStr::new(title), node };
        // SAFETY: valid table; the struct, the chain and the strings live for the call.
        check(unsafe { (self.api.register_node_section)(self.api.host, &raw) })
    }
}

impl FileTypes<'_> {
    /// Calls `f` with the raw struct; everything it points to lives for the call.
    fn with_raw<R>(&self, f: impl FnOnce(&FmFileTypes) -> R) -> R {
        let extensions = strs(self.extensions);
        let size = size_of::<FmFileTypes>();
        f(&FmFileTypes { size, id: FmStr::new(self.id), extensions: FmStrList::new(&extensions) })
    }
}
