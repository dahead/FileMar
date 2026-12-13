//! How a place is named on screen: one rule per kind of place for its caption (tab and window titles, crumbs,
//! favorites, history, drag badges), for the address bar's text while it is only shown, and for the text a click
//! starts editing. Kept here, not on `Place` in `filemar-fs`, because the virtual places' names are translated and
//! the trash's name is the system's.

use crate::format::path_title;
use filemar_fs::path::Place;
use filemar_fs::search::{SavedSearch, SavedSearchId};
use filemar_i18n::t;
use std::borrow::Cow;

/// The names of a place on screen. A saved search is named from `saved`, the saved searches of the settings.
pub trait PlaceLabel {
    /// The caption: a folder by its last name, a root (`/`, `C:\`) by its whole path, the root of an archive by the
    /// archive's file name, a server's root by its host, a share list by its server, a virtual place by its name.
    fn label<'a>(&'a self, saved: &[SavedSearch]) -> Cow<'a, str>;

    /// The address bar's text while it is only shown: a folder, an archive's folder, a server's folder and a share
    /// list by their whole address, a virtual place by its name.
    fn address<'a>(&'a self, saved: &[SavedSearch]) -> Cow<'a, str>;

    /// The text a click on the address bar starts editing, which leads back here when it is entered: the text form,
    /// except This PC by its name (the address parser reads it back).
    fn typed_text(&self) -> Cow<'_, str>;
}

impl PlaceLabel for Place {
    fn label<'a>(&'a self, saved: &[SavedSearch]) -> Cow<'a, str> {
        match self {
            Place::Folder(path) => path_title(path),
            Place::Archive(at) => at.inner.name().map_or_else(|| path_title(&at.file), Cow::Borrowed),
            Place::Remote(at) => Cow::Borrowed(at.name()),
            Place::Shares(server) => Cow::Borrowed(server.as_str()),
            Place::ThisPc | Place::Trash | Place::Jobs | Place::Tag(_) | Place::SavedSearch(_) | Place::Compare(_) => {
                virtual_name(self, saved)
            }
        }
    }

    fn address<'a>(&'a self, saved: &[SavedSearch]) -> Cow<'a, str> {
        match self {
            Place::Folder(path) => path.to_string_lossy(),
            Place::Archive(_) | Place::Remote(_) | Place::Shares(_) => {
                Cow::Owned(self.to_path().to_string_lossy().into())
            }
            Place::ThisPc | Place::Trash | Place::Jobs | Place::Tag(_) | Place::SavedSearch(_) | Place::Compare(_) => {
                virtual_name(self, saved)
            }
        }
    }

    fn typed_text(&self) -> Cow<'_, str> {
        match self {
            Place::Folder(path) => path.to_string_lossy(),
            Place::ThisPc => Cow::Borrowed(t("common.this_pc")),
            Place::Archive(_)
            | Place::Remote(_)
            | Place::Shares(_)
            | Place::Trash
            | Place::Jobs
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => Cow::Owned(self.to_path().to_string_lossy().into()),
        }
    }
}

/// The name of a virtual place (none for a folder of the file system: its name is its path's).
fn virtual_name<'a>(place: &Place, saved: &[SavedSearch]) -> Cow<'a, str> {
    match place {
        Place::ThisPc => Cow::Borrowed(t("common.this_pc")),
        Place::Trash => Cow::Borrowed(t(filemar_platform::current().capabilities().trash_name.label())),
        Place::Jobs => Cow::Borrowed(t("jobs.title")),
        Place::Tag(tag) => Cow::Owned(tag.to_string()),
        Place::SavedSearch(view) => Cow::Owned(saved_search_name(view.id, saved)),
        Place::Compare(id) => Cow::Owned(filemar_i18n::tf!("compare.tab_title", id)),
        Place::Folder(_) | Place::Archive(_) | Place::Remote(_) | Place::Shares(_) => Cow::Borrowed(""),
    }
}

/// The name of the saved search `id` among `saved`; a search that is gone by the default name of a new one.
pub fn saved_search_name(id: SavedSearchId, saved: &[SavedSearch]) -> String {
    match filemar_fs::search::saved_by_id(saved, id) {
        Some(search) => search.name.clone(),
        None => t("saved_search.default_name").to_owned(),
    }
}
