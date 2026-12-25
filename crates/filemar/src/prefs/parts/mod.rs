//! The state the settings pages keep between drawings, below the dialog: each page's part is an object of its own;
//! the pages (free functions) read and change them through the dialog.

pub(crate) mod backup;
pub(crate) mod clear_data;
pub(crate) mod favorites;
pub(crate) mod fields;
pub(crate) mod folder_apps;
pub(crate) mod groups;
pub(crate) mod list_editor;
pub(crate) mod os_switch;
pub(crate) mod shortcuts;
pub(crate) mod tags;

use filemar_core::custom_commands::CustomCommand;
use filemar_core::launch::CustomShell;
use filemar_fs::search::SavedSearch;
use list_editor::ListEditor;

/// The pages' state (a plain record: each part keeps its own rules).
pub(crate) struct Parts {
    pub(crate) shortcuts: shortcuts::Editor,
    pub(crate) groups: groups::GroupsPage,
    pub(crate) custom: ListEditor<CustomCommand>,
    pub(crate) folder_apps: folder_apps::FolderAppsPage,
    pub(crate) custom_shells: ListEditor<CustomShell>,
    pub(crate) backup: backup::Backup,
    pub(crate) clear_data: clear_data::ClearData,
    pub(crate) favorites: favorites::FavoritesPage,
    pub(crate) saved_searches: ListEditor<SavedSearch>,
    pub(crate) tags: tags::TagsPage,
    /// "Start with the system" and "Use filemar as default file manager (OS-wide)".
    pub(crate) os: os_switch::OsSwitches,
    pub(crate) fields: fields::Fields,
    /// Name of the window's renderer (about page).
    pub(crate) renderer: String,
}
