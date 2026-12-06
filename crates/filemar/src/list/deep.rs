//! The list's side of the items selected below the shown folder (`filemar_view::deep`): the status bar's count, the
//! totals, and the check after file operations whether they are still there.

use super::FileList;
use super::annotations::SelectionSummary;
use super::receive::Async;
use filemar_fs::archive::ArchiveFormat;
use filemar_view::deep::DeepSelection;
use std::path::PathBuf;

/// Files, folders, archives and the size of the files selected below the shown folder.
pub(super) fn summary(deep: &DeepSelection) -> SelectionSummary {
    let mut s = SelectionSummary::default();
    for (name, item) in deep.entries() {
        if item.kind.is_folder() {
            s.folders += 1;
        } else {
            s.files += 1;
            s.bytes += item.size;
            if ArchiveFormat::from_name(&name.to_string_lossy()).is_some() {
                s.archives += 1;
            }
        }
    }
    s
}

impl FileList {
    /// Number of the items selected below the shown folder.
    pub(crate) fn deep_count(&self) -> usize {
        self.core.deep().count()
    }

    /// Lets the items selected below the shown folder go.
    pub(super) fn deep_clear(&mut self) {
        self.core.deep_mut().clear();
    }

    /// What the status bar adds while items below the shown folder are selected: "and 5 selected in subfolders".
    pub(super) fn deep_status(&self) -> Option<String> {
        let n = self.core.deep().count();
        if n == 0 {
            return None;
        }
        let mut number = String::new();
        filemar_ui_base::format::thousands(n as u64, &mut number);
        Some(filemar_i18n::tn!("library.selected_below", n, number))
    }

    /// After file operations that changed `changed` folders: the items selected in them are looked for on a
    /// worker; the gone ones leave the selection.
    pub(in crate::list) fn deep_recheck(&mut self, changed: &[PathBuf]) {
        let case = filemar_platform::current().path_case();
        let paths: Vec<PathBuf> = self
            .core
            .deep()
            .items()
            .into_iter()
            .map(|i| i.path)
            .filter(|p| p.parent().is_some_and(|f| changed.iter().any(|c| case.is_under(f, c))))
            .collect();
        if paths.is_empty() {
            return;
        }
        let send = self.sender();
        filemar_ui_base::worker::detach("deep-recheck", move || {
            let gone: Vec<PathBuf> = paths.into_iter().filter(|p| std::fs::symlink_metadata(p).is_err()).collect();
            if !gone.is_empty() {
                send(Async::DeepGone(gone));
            }
        });
    }

    /// Items selected below the shown folder are gone.
    pub(super) fn set_deep_gone(&mut self, gone: &[PathBuf]) {
        self.core.deep_mut().remove_paths(gone);
    }
}
