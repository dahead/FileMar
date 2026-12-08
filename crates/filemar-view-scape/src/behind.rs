//! The hinterland in the landscape (`model::behind`): behind the overview stand the parent folder's platform with its
//! files and the shown folder's siblings, faint in the fog. A double click on the parent goes up, on a sibling opens
//! it, on one of the parent's files opens the file; a middle click opens a sibling in a new tab; drops onto them go
//! into their folders. They are not part of the list's selection. The survey read them with the scan, so it answers for
//! them, and names every block's item.

use super::Survey;
use crate::model::{Behind, Owner};
use filemar_fs::path::Place;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use std::path::PathBuf;

impl Survey {
    /// The name shown for `owner`.
    pub(super) fn name<'a>(&'a self, vcx: &'a ViewRead<'_>, owner: Owner) -> &'a str {
        match owner {
            Owner::Root => vcx
                .core
                .folder()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_else(|| vcx.core.folder().to_str().unwrap_or("")),
            Owner::Row(row) => vcx.display_name(vcx.core.shown().view()[row]),
            Owner::Node(n) => self.tree.as_ref().map_or("", |t| t.name(n)),
            Owner::Behind(i) => self.behind_name(i),
        }
    }

    /// The path of hinterland entry `entry`.
    fn behind_path(&self, entry: Behind) -> Option<PathBuf> {
        self.behind.as_deref().map(|h| h.path(entry))
    }

    /// The name shown for hinterland entry `entry`.
    pub(super) fn behind_name(&self, entry: Behind) -> &str {
        self.behind.as_deref().map_or("", |h| h.name(entry))
    }

    /// A double click on hinterland entry `entry`: up to the parent, into a sibling, or the parent's file opened.
    pub(super) fn open_behind(&self, vcx: &mut ViewMut<'_>, entry: Behind) {
        let Some(path) = self.behind_path(entry) else { return };
        match entry {
            Behind::Parent => vcx.request(ListRequest::GoUp),
            Behind::Sibling(_) => {
                if let Some(place) = vcx.place_at(&path) {
                    vcx.request(ListRequest::Navigate { place, reselect: None });
                }
            }
            Behind::File(_) => {
                let Some(file) = vcx.place_at(&path).and_then(Place::into_item_location) else { return };
                if let Some(path) = file.item_path() {
                    vcx.emit(ViewEvent::Opened(vec![path]));
                }
                vcx.request(ListRequest::OpenFiles(vec![file]));
            }
        }
    }

    /// A middle click on hinterland entry `entry`: a folder opens in a new tab.
    pub(super) fn behind_new_tab(&self, vcx: &mut ViewMut<'_>, entry: Behind) {
        match entry {
            Behind::Parent | Behind::Sibling(_) => {
                if let Some(place) = self.behind_path(entry).and_then(|path| vcx.place_at(&path)) {
                    vcx.emit(ViewEvent::OpenInNewTab(place));
                }
            }
            Behind::File(_) => {}
        }
    }

    /// The folder a drop onto hinterland entry `entry` goes to: the parent's for its files.
    pub(super) fn behind_drop(&self, entry: Behind) -> Option<PathBuf> {
        match entry {
            Behind::File(_) => self.behind_path(Behind::Parent),
            Behind::Parent | Behind::Sibling(_) => self.behind_path(entry),
        }
    }

    /// What the information panel says about hinterland entry `entry`: what it is (a file: its size) and its path.
    pub(super) fn describe_behind(&self, entry: Behind) -> Option<(String, PathBuf)> {
        let h = self.behind.as_deref()?;
        let kind = match entry {
            Behind::Parent => filemar_i18n::t("scape.parent_folder").to_owned(),
            Behind::Sibling(_) => filemar_i18n::t("list.folder").to_owned(),
            Behind::File(file) => {
                let mut size = String::new();
                filemar_ui_base::format::size_human(h.file_size(file), &mut size);
                size
            }
        };
        Some((kind, h.path(entry)))
    }
}
