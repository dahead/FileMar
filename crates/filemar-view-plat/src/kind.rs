//! Picking the shown folder's theme: its kind (core `plat::kind`: a repository, the Downloads folder, mostly images,
//! mostly audio, or anything else) gives the family, a hash of its path the variant within it. The kind is worked
//! out again whenever the folder's content changes, from one pass over its items counted by extension, with the
//! kind it had before (remembered in the session) for the hysteresis, so a few added files never flip the theme
//! and the folder looks the same the next time.

use super::art;
use super::paint::PlatCanvas;
use filemar_core::session::Session;
use filemar_platform::{Location, LocationKind};
use filemar_scenes::plat::{self, Content, Family};
use filemar_scenes::scape::FileClass;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use std::path::Path;

impl PlatCanvas {
    /// Picks the theme for the shown folder when its content changed since the last pick.
    pub(crate) fn pick_theme(&mut self, vcx: &mut ViewMut<'_>, seed: u32, cx: &mut App) {
        let key = (vcx.core.content().load_generation(), vcx.core.content().version());
        if self.theme_for == Some(key) {
            return;
        }
        if vcx.is_loading() {
            // Until the folder is read, the kind it had the last time.
            self.theme = theme_of(vcx.host().session(cx), vcx.core.folder());
            return;
        }
        self.theme_for = Some(key);
        let path_key = filemar_platform::current().path_case().path_key(vcx.core.folder());
        let content = content(&vcx.read(), cx);
        let host = vcx.host();
        let before = host.session(cx).plat_kinds.get(&path_key);
        let family = plat::classify(&content, before);
        if before != Some(family) {
            host.change_session(cx, &mut |s| {
                s.plat_kinds.set(&path_key, family);
            });
        }
        self.theme = art::theme_for(family, seed);
    }
}

/// What the shown folder holds, as far as its kind goes (hidden items too: the kind does not change with them
/// shown or not).
fn content(vcx: &ViewRead<'_>, cx: &gpui::App) -> Content {
    let l = vcx.core.listing();
    let mut by_ext = vec![0u32; l.extensions().len().max(1)];
    let mut content = Content::default();
    for i in l.ixs() {
        let it = &l[i];
        if it.is_dir() {
            content.repository |= l.name(i) == ".git";
            continue;
        }
        content.files += 1;
        content.repository |= l.name(i) == ".git";
        if let Some(n) = by_ext.get_mut(it.ext_id as usize) {
            *n += 1;
        }
    }
    for (id, &n) in by_ext.iter().enumerate().filter(|(_, n)| **n > 0) {
        match FileClass::of(l.extensions().name(id as u16)) {
            FileClass::Image => content.images += n,
            FileClass::Audio => content.audio += n,
            _ => {}
        }
    }
    content.downloads = is_downloads(vcx.host().locations(cx), vcx.core.folder());
    content
}

fn is_downloads(locations: &[Location], folder: &Path) -> bool {
    let case = filemar_platform::current().path_case();
    let key = case.path_key(folder);
    locations.iter().any(|l| l.kind == LocationKind::Downloads && case.path_key(&l.path) == key)
}

/// The theme a folder the view showed before has (its remembered kind, else the default family).
pub(super) fn theme_of(session: &Session, path: &Path) -> usize {
    let key = filemar_platform::current().path_case().path_key(path);
    let family = session.plat_kinds.get(&key).unwrap_or(Family::Outdoor);
    art::theme_for(family, super::hash_of(path) as u32)
}
