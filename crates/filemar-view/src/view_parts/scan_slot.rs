//! What a view's background scan works on: the folder scanned (`root`), the model the last scan made (`M`, shared
//! with the workers), the scan's job (`J`: a `ScanJob` or a view's own state around one), how many models arrived,
//! and whether the watcher changed the folder since (patched in once the running scan is done). A refresh scans
//! again: the scan's source carries the list's refresh generation (`Content::refresh_generation`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct ScanSlot<M, J> {
    root: Option<PathBuf>,
    model: Option<Arc<M>>,
    job: J,
    arrivals: u64,
    stale: bool,
}

impl<M, J: Default> Default for ScanSlot<M, J> {
    fn default() -> Self {
        Self { root: None, model: None, job: J::default(), arrivals: 0, stale: false }
    }
}

impl<M, J> ScanSlot<M, J> {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Whether `folder` is the scanned one.
    pub fn is_root(&self, folder: &Path) -> bool {
        self.root.as_deref() == Some(folder)
    }

    /// Another folder: its model is made anew and nothing waits to be patched in.
    pub fn set_root(&mut self, folder: PathBuf) {
        (self.root, self.model, self.stale) = (Some(folder), None, false);
    }

    /// The folder is taken anew at the next sync (the model stays until then).
    pub fn forget_root(&mut self) {
        self.root = None;
    }

    pub fn model(&self) -> Option<&Arc<M>> {
        self.model.as_ref()
    }

    /// The model itself.
    pub fn get(&self) -> Option<&M> {
        self.model.as_deref()
    }

    /// A new model arrived; it is counted.
    pub fn put_model(&mut self, model: Arc<M>) {
        self.arrivals += 1;
        self.model = Some(model);
    }

    /// The model goes until the next one arrives.
    pub fn drop_model(&mut self) {
        self.model = None;
    }

    /// How many models arrived: what a model's derived data was made for.
    pub fn arrivals(&self) -> u64 {
        self.arrivals
    }

    /// The watcher changed the shown folder (`changed`): patched in once the running scan is done.
    pub fn changes(&mut self, changed: bool) {
        if changed && self.root.is_some() {
            self.stale = true;
        }
    }

    pub fn is_stale(&self) -> bool {
        self.stale
    }

    pub fn set_stale(&mut self, stale: bool) {
        self.stale = stale;
    }

    pub fn job(&self) -> &J {
        &self.job
    }

    pub fn job_mut(&mut self) -> &mut J {
        &mut self.job
    }
}
