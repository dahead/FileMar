//! The settings window (Tools → Settings, Ctrl+,): pages on the left, a search box across all pages, changes take
//! effect at once (no OK/Cancel – every setting shows its state and can be switched back). F1 opens it on the
//! keyboard shortcuts page, Help → About on the about page, Help → Check for updates on the updates page. A modal
//! dialog of the window; changes go through the `SettingsStore` global, so every window (theme, language, keymap)
//! follows at once.

mod about;
mod backup;
mod clear_data;
mod cloud;
mod cloud_rsync;
mod custom;
mod custom_shells;
mod dates;
mod dialog;
mod favorites;
mod files;
mod floating;
mod folder_apps;
mod groups;
mod hosts;
mod icons;
mod msg;
mod page;
mod pages;
mod parts;
mod record_rows;
mod rows;
mod saved_searches;
mod search_text;
mod sections;
mod setting_id;
mod shortcuts;
mod tags;
mod theme_card;
mod typed;
mod updates;
mod view;
mod view_rows;

pub(crate) use dialog::{SettingsDialog, SettingsEvent};
pub(crate) use hosts::{GroupCmd, GroupHost, SavedSearchHost, SyncHost, TagHost, UpdateHost, UpdateState, WindowInfo};
pub(crate) use page::{Page, SettingsAt, SettingsSection};
