//! The state the settings pages keep between drawings, below the dialog: each page's part is an object of its own;
//! the pages (free functions) read and change them through the dialog.

pub(crate) mod backup;
pub(crate) mod custom;
pub(crate) mod custom_shells;
pub(crate) mod favorites;
pub(crate) mod fields;
pub(crate) mod folder_apps;
pub(crate) mod groups;
pub(crate) mod os_switch;
pub(crate) mod saved;
pub(crate) mod shortcuts;
pub(crate) mod tags;

/// The pages' state (a plain record: each part keeps its own rules).
pub(crate) struct Parts {
    pub(crate) shortcuts: shortcuts::Editor,
    pub(crate) groups: groups::GroupsPage,
    pub(crate) custom: custom::CustomPage,
    pub(crate) folder_apps: folder_apps::FolderAppsPage,
    pub(crate) custom_shells: custom_shells::CustomShellsPage,
    pub(crate) backup: backup::Backup,
    pub(crate) favorites: favorites::FavoritesPage,
    /// The saved search last removed on the Navigation pane page ("Undo").
    pub(crate) saved_removed: Option<saved::Removed>,
    pub(crate) tags: tags::TagsPage,
    /// "Start with the system" and "Open folders with filemar".
    pub(crate) os: os_switch::OsSwitches,
    pub(crate) fields: fields::Fields,
    /// Name of the window's renderer (about page).
    pub(crate) renderer: String,
}
