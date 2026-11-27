//! The hinterland in the landscape (core `scape::behind`): behind the overview stand the parent folder's platform
//! with its files and the shown folder's siblings, faint in the fog. A double click on the parent goes up, on a
//! sibling opens it, on one of the parent's files opens the file; a middle click opens a sibling in a new tab;
//! drops onto them go into their folders. They are not part of the list's selection.

use super::super::{FileList, ListEvent};
use super::Scape;
use crate::list::view_cx::{ListRequest, ViewMut};
use filemar_core::scape::behind::BehindKind;
use gpui::Context;
use std::path::PathBuf;

impl Scape {
    /// The path of hinterland entry `i`.
    pub(super) fn behind_path(&self, i: u32) -> Option<PathBuf> {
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
    pub(super) fn open_behind(&mut self, vcx: &mut ViewMut<'_>, i: u32, cx: &mut Context<FileList>) {
        let (Some(kind), Some(path)) = (self.behind_kind(i), self.behind_path(i)) else { return };
        match kind {
            BehindKind::Parent => vcx.request(ListRequest::GoUp),
            BehindKind::Folder => vcx.request(ListRequest::Navigate { path, reselect: None }),
            BehindKind::File(_) => {
                cx.emit(ListEvent::Opened(vec![path.clone()]));
                vcx.core.open_files(vec![path]);
            }
        }
    }

    /// A middle click on hinterland entry `i`: a folder opens in a new tab.
    pub(super) fn behind_new_tab(&mut self, i: u32, cx: &mut Context<FileList>) {
        if matches!(self.behind_kind(i), Some(BehindKind::Parent | BehindKind::Folder))
            && let Some(path) = self.behind_path(i)
        {
            cx.emit(ListEvent::OpenInNewTab(path));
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
            BehindKind::Parent => out[0] = filemar_core::i18n::t("scape.parent_folder").to_owned(),
            BehindKind::Folder => out[0] = filemar_core::i18n::t("list.core.folder").to_owned(),
            BehindKind::File(_) => {
                let size = self.behind.as_deref().map_or(0, |h| h.entries[i as usize].size);
                super::super::format::size_human(size, &mut out[0]);
            }
        }
        if let Some(path) = self.behind_path(i) {
            out[3] = path.to_string_lossy().into_owned();
        }
    }
}
