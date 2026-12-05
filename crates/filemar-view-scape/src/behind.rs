//! The hinterland in the landscape (`model::behind`): behind the overview stand the parent folder's platform with its
//! files and the shown folder's siblings, faint in the fog. A double click on the parent goes up, on a sibling opens
//! it, on one of the parent's files opens the file; a middle click opens a sibling in a new tab; drops onto them go
//! into their folders. They are not part of the list's selection. The survey read them with the scan, so it answers for
//! them, and names every block's item.

use super::Survey;
use crate::model::{BehindKind, Owner};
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
            Owner::Row(row) => vcx.display_name(vcx.core.shown().view()[row as usize]),
            Owner::Node(n) => self.tree.as_ref().map_or("", |t| t.name(n)),
            Owner::Behind(i) => self.behind_name(i),
        }
    }

    /// The path of hinterland entry `i`.
    fn behind_path(&self, i: u32) -> Option<PathBuf> {
        self.behind.as_deref().map(|h| h.path(i))
    }

    /// The name shown for hinterland entry `i`.
    pub(super) fn behind_name(&self, i: u32) -> &str {
        self.behind.as_deref().map_or("", |h| h.name(i))
    }

    fn behind_kind(&self, i: u32) -> Option<BehindKind> {
        self.behind.as_deref().map(|h| h.kind(i))
    }

    /// A double click on hinterland entry `i`: up to the parent, into a sibling, or the parent's file opened.
    pub(super) fn open_behind(&self, vcx: &mut ViewMut<'_>, i: u32) {
        let (Some(kind), Some(path)) = (self.behind_kind(i), self.behind_path(i)) else { return };
        match kind {
            BehindKind::Parent => vcx.request(ListRequest::GoUp),
            BehindKind::Folder => {
                if let Some(place) = vcx.place_at(&path) {
                    vcx.request(ListRequest::Navigate { place, reselect: None });
                }
            }
            BehindKind::File(_) => {
                let Some(file) = vcx.place_at(&path).and_then(Place::into_item_location) else { return };
                if let Some(path) = file.item_path() {
                    vcx.emit(ViewEvent::Opened(vec![path]));
                }
                vcx.request(ListRequest::OpenFiles(vec![file]));
            }
        }
    }

    /// A middle click on hinterland entry `i`: a folder opens in a new tab.
    pub(super) fn behind_new_tab(&self, vcx: &mut ViewMut<'_>, i: u32) {
        if matches!(self.behind_kind(i), Some(BehindKind::Parent | BehindKind::Folder))
            && let Some(place) = self.behind_path(i).and_then(|path| vcx.place_at(&path))
        {
            vcx.emit(ViewEvent::OpenInNewTab(place));
        }
    }

    /// The folder a drop onto hinterland entry `i` goes to: the parent's for its files.
    pub(super) fn behind_drop(&self, i: u32) -> Option<PathBuf> {
        match self.behind_kind(i)? {
            BehindKind::File(_) => self.behind_path(0),
            _ => self.behind_path(i),
        }
    }

    /// What the information panel says about hinterland entry `i` (first line) and its path (last line).
    pub(super) fn describe_behind(&self, i: u32, out: &mut [String; 4]) {
        let Some(kind) = self.behind_kind(i) else { return };
        match kind {
            BehindKind::Parent => out[0] = filemar_i18n::t("scape.parent_folder").to_owned(),
            BehindKind::Folder => out[0] = filemar_i18n::t("list.folder").to_owned(),
            BehindKind::File(_) => {
                let size = self.behind.as_deref().map_or(0, |h| h.size(i));
                filemar_ui_base::format::size_human(size, &mut out[0]);
            }
        }
        if let Some(path) = self.behind_path(i) {
            out[3] = path.to_string_lossy().into_owned();
        }
    }
}
