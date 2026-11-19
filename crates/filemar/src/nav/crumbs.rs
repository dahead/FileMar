//! Breadcrumbs of the address bar: one button per folder of the path and a chevron behind each that opens the
//! picker with its subfolders. When the path does not fit, the leading folders move into a "…" menu. The crumbs of
//! a folder are built once (labels measured once) and kept until the folder changes.

use crate::theme::metrics as m;
use filemar_core::virtual_folder;
use std::path::{Component, Path, PathBuf};

pub const CRUMB_PAD: f32 = 6.0;
pub const OVERFLOW_WIDTH: f32 = 26.0;

pub struct Crumb {
    pub path: PathBuf,
    pub label: String,
    /// Label width (points).
    pub width: f32,
}

impl Crumb {
    /// Width of the crumb with its padding and chevron.
    pub fn full_width(&self) -> f32 {
        self.width + 2.0 * CRUMB_PAD + m::CRUMB_CHEVRON
    }
}

#[derive(Default)]
pub struct Crumbs {
    of: PathBuf,
    pub list: Vec<Crumb>,
}

impl Crumbs {
    /// Builds the crumbs of `folder` (unless they are built already); `measure` gives a label's width.
    pub fn rebuild(&mut self, folder: &Path, measure: &mut dyn FnMut(&str) -> f32) {
        if self.of == folder && !self.list.is_empty() {
            return;
        }
        self.of = folder.to_path_buf();
        self.list.clear();
        // The trash stands alone, like Explorer's Recycle Bin, and so do a tag's view and the jobs view.
        let alone = match virtual_folder::tag_name(folder) {
            Some(tag) => Some(tag.to_owned()),
            None if virtual_folder::is_trash(folder) => {
                Some(filemar_core::i18n::t(filemar_platform::current().capabilities().trash_name).to_owned())
            }
            None if virtual_folder::is_jobs(folder) => Some(filemar_core::i18n::t("jobs.title").to_owned()),
            None => virtual_folder::compare_job(folder).map(|id| filemar_core::tf!("compare.tab_title", id)),
        };
        if let Some(label) = alone {
            let width = measure(&label);
            self.list.push(Crumb { path: folder.to_path_buf(), label, width });
            return;
        }
        // A server: its address, then its folders.
        if let Some(remote) = filemar_core::remote::RemotePath::parse(folder) {
            let mut at = filemar_core::remote::RemotePath { server: remote.server.clone(), path: "/".into() };
            let label = remote.server.key();
            self.list.push(Crumb { path: at.to_path(), width: measure(&label), label });
            for part in remote.path.split('/').filter(|p| !p.is_empty()) {
                at = at.join(part);
                self.list.push(Crumb { path: at.to_path(), label: part.to_owned(), width: measure(part) });
            }
            return;
        }
        // Like Explorer, every path starts at "This PC" (its chevron lists the drives).
        let this_pc = filemar_core::i18n::t("common.this_pc").to_owned();
        let width = measure(&this_pc);
        self.list.push(Crumb { path: PathBuf::from(virtual_folder::THIS_PC), label: this_pc, width });
        if virtual_folder::is_this_pc(folder) {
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
            self.list.push(Crumb { path: acc.clone(), label, width });
        }
    }

    /// Index of the first crumb shown in `width`: the ones before it go into the overflow menu; the last crumb is
    /// always shown.
    pub fn first_shown(&self, width: f32) -> usize {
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

#[cfg(test)]
mod tests {
    use super::Crumbs;
    use std::path::Path;

    #[test]
    fn crumbs_start_at_this_pc_and_end_at_the_folder() {
        let mut crumbs = Crumbs::default();
        crumbs.rebuild(Path::new("/home/user"), &mut |s| s.len() as f32 * 7.0);
        let labels: Vec<&str> = crumbs.list.iter().skip(1).map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["/", "home", "user"]);
    }

    #[test]
    fn leading_crumbs_overflow_first() {
        let mut crumbs = Crumbs::default();
        crumbs.rebuild(Path::new("/aaaa/bbbb/cccc/dddd"), &mut |_| 40.0);
        let first = crumbs.first_shown(200.0);
        assert!(first > 0 && first < crumbs.list.len());
        assert_eq!(crumbs.first_shown(10_000.0), 0);
        assert_eq!(crumbs.first_shown(1.0), crumbs.list.len() - 1);
    }
}
