//! Picking the shown folder's theme: its kind (`model::kind`: a repository, the Downloads folder, mostly images, mostly
//! audio, or anything else) gives the family, a hash of its path the variant within it. The kind is worked out again
//! whenever the folder's content changes, from one pass over its items counted by extension; nothing is remembered.

use super::art;
use super::paint::PlatCanvas;
use crate::model::{self, Content, Family, ThemeId};
use filemar_fs::listing::FolderMarker;
use filemar_fs::path::PathCase;
use filemar_fs::tree::FileClass;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::{Location, LocationKind};
use gpui::App;
use std::path::Path;

/// What a theme was picked for: the load and the content's version.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ThemeFor {
    load: u64,
    content: u64,
}

impl PlatCanvas {
    /// Picks the theme for the shown folder when its content changed since the last pick.
    pub(crate) fn pick_theme(&mut self, vcx: &mut ViewMut<'_>, seed: u32, cx: &mut App) {
        let key = ThemeFor { load: vcx.core.content().load_generation(), content: vcx.core.content().version() };
        if self.theme_for == Some(key) {
            return;
        }
        if vcx.is_loading() {
            // Until the folder is read, the default family.
            self.theme = theme_of(vcx.core.folder());
            return;
        }
        self.theme_for = Some(key);
        let family = model::classify(&content(&vcx.read(), cx));
        self.theme = art::theme_for(family, seed);
    }
}

/// What the shown folder holds, as far as its kind goes (hidden items too: the kind does not change with them
/// shown or not).
fn content(vcx: &ViewRead<'_>, cx: &gpui::App) -> Content {
    let l = vcx.core.listing();
    let mut by_ext = l.extensions().table(0u32);
    let mut content = Content::default();
    for i in l.ixs() {
        let it = &l[i];
        match FolderMarker::of_name(l.name(i)) {
            Some(FolderMarker::Repository) => content.repository = true,
            None => {}
        }
        if it.is_dir() {
            continue;
        }
        content.files += 1;
        by_ext[it.ext_id] += 1;
    }
    for (id, &n) in by_ext.iter().filter(|(_, n)| **n > 0) {
        match FileClass::of(id.and_then(|id| l.extensions().get(id))) {
            FileClass::Image => content.images += n,
            FileClass::Audio => content.audio += n,
            FileClass::Code
            | FileClass::Document
            | FileClass::Video
            | FileClass::Archive
            | FileClass::Binary
            | FileClass::Other => {}
        }
    }
    content.downloads = is_downloads(vcx.host().locations(cx), vcx.core.folder(), vcx.host().path_case());
    content
}

fn is_downloads(locations: &[Location], folder: &Path, case: PathCase) -> bool {
    let key = case.path_key(folder);
    locations.iter().any(|l| l.kind == LocationKind::Downloads && case.path_key(&l.path) == key)
}

/// The theme of a folder whose content is not read: the default family, its variant by the path.
pub(super) fn theme_of(path: &Path) -> ThemeId {
    art::theme_for(Family::Outdoor, super::hash_of(path) as u32)
}
