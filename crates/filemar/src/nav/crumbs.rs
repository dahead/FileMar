//! Breadcrumbs of the address bar: one button per folder of the path and a chevron behind each that opens the
//! picker with its subfolders. When the path does not fit, the leading folders move into a "…" menu. The crumbs of
//! a folder are built once (labels measured once) and kept until the folder changes.

use filemar_fs::path::{Place, PlaceKind};
use filemar_ui_base::theme::metrics as m;
use std::path::{Component, PathBuf};

pub(crate) const CRUMB_PAD: f32 = 6.0;
pub(crate) const OVERFLOW_WIDTH: f32 = 26.0;

pub(crate) struct Crumb {
    pub(crate) path: PathBuf,
    pub(crate) label: String,
    /// Label width (points).
    pub(crate) width: f32,
    /// A file drag can drop into the crumb's folder (not into a virtual folder).
    pub(crate) drop: bool,
}

impl Crumb {
    /// Width of the crumb with its padding and chevron.
    pub(crate) fn full_width(&self) -> f32 {
        self.width + 2.0 * CRUMB_PAD + m::CRUMB_CHEVRON
    }
}

#[derive(Default)]
pub(crate) struct Crumbs {
    of: PathBuf,
    list: Vec<Crumb>,
}

impl Crumbs {
    /// The crumbs, the root first.
    pub(crate) fn list(&self) -> &[Crumb] {
        &self.list
    }

    /// Builds the crumbs of `folder` (unless they are built already); `measure` gives a label's width.
    pub(crate) fn rebuild(&mut self, place: &Place, measure: &mut dyn FnMut(&str) -> f32) {
        let folder = place.path();
        if self.of == folder && !self.list.is_empty() {
            return;
        }
        self.of = folder.to_path_buf();
        self.list.clear();
        // The trash stands alone, like Explorer's Recycle Bin, and so do a tag's view, a saved search's view and the
        // jobs view.
        let kind = place.kind();
        let alone = match kind {
            PlaceKind::Tag | PlaceKind::Search => kind.name_in(folder).map(str::to_owned),
            PlaceKind::Trash => Some(filemar_i18n::t(filemar_platform::current().capabilities().trash_name).to_owned()),
            PlaceKind::Jobs => Some(filemar_i18n::t("jobs.title").to_owned()),
            PlaceKind::Compare(id) => Some(filemar_i18n::tf!("compare.tab_title", id)),
            _ => None,
        };
        if let Some(label) = alone {
            let width = measure(&label);
            self.list.push(Crumb { path: folder.to_path_buf(), label, width, drop: false });
            return;
        }
        // A server: its address, then its folders.
        if let Some(remote) = kind.remote_path() {
            let mut at = filemar_fs::server::RemotePath::root(remote.server.clone());
            let label = remote.server.to_string();
            self.list.push(Crumb { path: at.to_path(), width: measure(&label), label, drop: true });
            for part in remote.path.parts().filter_map(filemar_fs::path::FileName::new) {
                at = at.join(&part);
                let label = part.to_string();
                self.list.push(Crumb { path: at.to_path(), width: measure(&label), label, drop: true });
            }
            return;
        }
        // Like Explorer, every path starts at "This PC" (its chevron lists the drives).
        let this_pc = filemar_i18n::t("common.this_pc").to_owned();
        let width = measure(&this_pc);
        self.list.push(Crumb { path: Place::this_pc().into_path(), label: this_pc, width, drop: false });
        if kind.is_this_pc() {
            return;
        }
        let mut acc = PathBuf::new();
        let mut prefix: Option<String> = None;
        for comp in folder.components() {
            acc.push(comp);
            let label = match comp {
                Component::Prefix(p) => {
                    prefix = Some(p.as_os_str().to_string_lossy().into_owned());
                    continue;
                }
                Component::RootDir => prefix.take().unwrap_or_else(|| "/".to_owned()),
                Component::Normal(name) => name.to_string_lossy().into_owned(),
                Component::CurDir | Component::ParentDir => continue,
            };
            let width = measure(&label);
            let drop = !PlaceKind::of(&acc, &filemar_platform::place_rules()).is_virtual();
            self.list.push(Crumb { path: acc.clone(), label, width, drop });
        }
    }

    /// Index of the first crumb shown in `width`: the ones before it go into the overflow menu; the last crumb is
    /// always shown.
    pub(crate) fn first_shown(&self, width: f32) -> usize {
        let mut used = 0.0;
        let mut first = self.list.len();
        while first > 0 {
            let w = self.list[first - 1].full_width();
            let room = width - if first > 1 { OVERFLOW_WIDTH } else { 0.0 };
            if used + w > room && first < self.list.len() {
                break;
            }
            used += w;
            first -= 1;
        }
        first
    }
}
