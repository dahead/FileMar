//! Picking the shown folder's theme: its kind (core `plat::kind`: a repository, the Downloads folder, mostly images,
//! mostly audio, or anything else) gives the family, a hash of its path the variant within it. The kind is worked
//! out again whenever the folder's content changes, from one pass over its items counted by extension, with the
//! kind it had before (remembered in the session) for the hysteresis, so a few added files never flip the theme
//! and the folder looks the same the next time.

use super::super::FileList;
use super::Plat;
use super::art;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use filemar_core::plat::kind::{self, Content, Family};
use filemar_core::scape::class::FileClass;
use filemar_platform::LocationKind;
use gpui::{BorrowAppContext, Context};
use std::path::Path;

impl Plat {
    /// Picks the theme for the shown folder when its content changed since the last pick.
    pub(super) fn pick_theme(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let key = (vcx.core.load_generation, vcx.core.content_version);
        if self.theme_for == Some(key) {
            return;
        }
        if vcx.is_loading() {
            // Until the folder is read, the kind it had the last time.
            self.theme = self.theme_of(&vcx.read(), &vcx.core.folder, cx);
            return;
        }
        self.theme_for = Some(key);
        let path_key = vcx.core.platform.path_case().path_key(&vcx.core.folder);
        let content = self.content(&vcx.read(), cx);
        let shared = Shared::get(cx);
        let before = shared.session.plat_kinds.get(&path_key);
        let family = kind::classify(&content, before);
        if before != Some(family) {
            cx.update_global::<Shared, _>(|s, _| {
                if s.session.plat_kinds.set(&path_key, family) {
                    s.session_dirty = true;
                }
            });
        }
        self.theme = art::theme_for(family, self.seed);
    }

    /// What the shown folder holds, as far as its kind goes (hidden items too: the kind does not change with them
    /// shown or not).
    fn content(&self, vcx: &ViewRead<'_>, cx: &gpui::App) -> Content {
        let l = &vcx.core.listing;
        let mut by_ext = vec![0u32; l.extensions().len().max(1)];
        let mut content = Content::default();
        for i in 0..l.len() {
            let it = l.item(i);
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
        content.downloads = self.is_downloads(vcx, &vcx.core.folder, cx);
        content
    }

    fn is_downloads(&self, vcx: &ViewRead<'_>, folder: &Path, cx: &gpui::App) -> bool {
        let case = vcx.core.platform.path_case();
        let key = case.path_key(folder);
        let locations = Shared::get(cx).locations.get();
        locations
            .is_some_and(|all| all.iter().any(|l| l.kind == LocationKind::Downloads && case.path_key(&l.path) == key))
    }

    /// The theme a folder the view showed before has (its remembered kind, else the default family).
    pub(super) fn theme_of(&self, vcx: &ViewRead<'_>, path: &Path, cx: &gpui::App) -> usize {
        let key = vcx.core.platform.path_case().path_key(path);
        let family = Shared::get(cx).session.plat_kinds.get(&key).unwrap_or(Family::Outdoor);
        art::theme_for(family, super::hash_of(path) as u32)
    }
}
