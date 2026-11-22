//! The landscape's subfolder scan on a worker (core `scape::scan`): started once the shown folder is read
//! (again after a refresh), cancelled when the list moves on; the result replaces the scene's subfolder contents.
//! Search results, archives and virtual folders are not scanned.

use super::super::FileList;
use super::super::receive::Async;
use filemar_core::control::Control;
use filemar_core::scape::scan::{Limits, Tree, scan};
use filemar_core::scape::scene::MAX_ROOT_DIRS;
use std::sync::Arc;

/// A running or finished scan: the load generation it is for.
#[derive(Default)]
pub(in crate::list) struct ScanState {
    generation: Option<u64>,
    job: Option<Control>,
}

impl FileList {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn scape_scan(&mut self) {
        let generation = self.load_generation;
        if self.is_loading() || self.scape.scan.generation == Some(generation) {
            return;
        }
        if let Some(old) = self.scape.scan.job.take() {
            old.cancel();
        }
        self.scape.scan.generation = Some(generation);
        if self.search.is_some() || !self.has_local_items() {
            return;
        }
        let tops: Vec<std::ffi::OsString> = self
            .view
            .iter()
            .filter(|&&i| self.listing.item(i as usize).is_dir())
            .take(MAX_ROOT_DIRS)
            .map(|&i| self.listing.os_name(i as usize).to_owned())
            .collect();
        if tops.is_empty() {
            return;
        }
        let control = Control::new();
        self.scape.scan.job = Some(control.clone());
        let limits = Limits { show_hidden: self.show_hidden, ..Limits::default() };
        let (send, reader, root) = (self.sender(), self.platform.dir_reader(), self.folder.clone());
        let _ = std::thread::Builder::new().name("scape-scan".into()).spawn(move || {
            if let Ok(tree) = scan(&root, &tops, reader.as_ref(), limits, &control) {
                send(Async::Scape(generation, Arc::new(tree)));
            }
        });
    }

    /// A scan arrived from the worker; one for an older load is dropped.
    pub(in crate::list) fn set_scape_tree(&mut self, generation: u64, tree: Arc<Tree>) {
        if generation != self.load_generation {
            return;
        }
        self.scape.scan.job = None;
        self.scape.tree = Some(tree);
        self.scape.tree_version += 1;
        self.scape.picked.clear();
        // The filter keeps the subfolders with matches below them, which only the scan knows.
        if self.is_filtered() {
            self.rebuild_view();
        }
    }

    /// The list shows another folder: the old scan stops and its contents go.
    pub(super) fn scape_forget_scan(&mut self) {
        if let Some(job) = self.scape.scan.job.take() {
            job.cancel();
        }
        self.scape.scan.generation = None;
        if self.scape.tree.take().is_some() {
            self.scape.tree_version += 1;
        }
        self.scape.picked.clear();
    }
}
