//! The real files of a drag out of an archive ([`Extraction`]): extracted to a temporary folder by a worker started
//! with the drag, and how far they are ([`Prepared`]).

use crate::remote_files::MaterializeError;
use filemar_fs::path::{ItemLocation, LocalPath};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The real files a drag hands to a drop or to another program.
pub(crate) enum Prepared<'a> {
    /// The dragged items are real files themselves.
    NotNeeded,
    /// Items of an archive whose copies are still being extracted.
    Pending,
    /// The extracted copies of items of an archive.
    Ready(&'a [LocalPath]),
    /// The items of an archive could not be extracted (a drop says why: it waits for the copies itself).
    Failed,
}

/// The extracted copies of a drag out of an archive, made by a worker started with the drag. Every drag start
/// makes one: a drag that ends without using them (released on the list it came from, Esc) stops the worker and
/// removes its folder, instead of leaving a full copy in the temporary folder until exit.
#[derive(Default)]
pub(crate) struct Extraction {
    copies: Arc<Copies>,
    control: filemar_fs::control::Control,
    used: std::sync::atomic::AtomicBool,
}

/// What the worker fills in.
#[derive(Default)]
struct Copies {
    result: OnceLock<Result<Vec<LocalPath>, MaterializeError>>,
    temp: std::sync::Mutex<Option<PathBuf>>,
}

impl Copies {
    fn remove_temp(&self) {
        if let Some(temp) = self.temp.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = std::fs::remove_dir_all(temp);
        }
    }
}

impl Extraction {
    /// Starts the worker that extracts `items`.
    pub(super) fn start(items: Vec<ItemLocation>) -> Arc<Extraction> {
        let extraction = Arc::new(Extraction::default());
        let (copies, control) = (extraction.copies.clone(), extraction.control.clone());
        let spawned = filemar_ui_base::worker::start("zip-drag", move || {
            let mut made = |temp: &Path| *copies.temp.lock().unwrap_or_else(|e| e.into_inner()) = Some(temp.into());
            let _ = copies.result.set(crate::remote_files::materialize_with(&items, &control, &mut made));
            // The drag ended unused while this ran (see `Drop`): the copies go.
            if control.is_cancelled() {
                copies.remove_temp();
            }
        });
        if let Err(e) = spawned {
            let _ = extraction.copies.result.set(Err(e.into()));
        }
        extraction
    }

    /// How far the copies are.
    pub(super) fn state(&self) -> Prepared<'_> {
        match self.copies.result.get() {
            None => Prepared::Pending,
            Some(Ok(paths)) => Prepared::Ready(paths),
            Some(Err(_)) => Prepared::Failed,
        }
    }

    /// Waits for the copies (blocking; from a worker) and keeps them: a copy job reads them.
    pub(crate) fn take(&self) -> Result<Vec<LocalPath>, MaterializeError> {
        self.keep();
        self.copies.result.wait().clone()
    }

    /// The copies are handed on (a drop, a drag out of the window): they stay until filemar exits.
    pub(crate) fn keep(&self) {
        self.used.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Drop for Extraction {
    fn drop(&mut self) {
        if self.used.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        // A worker still running sees the cancel and removes its folder itself; one that is done is cleaned here.
        self.control.cancel();
        if self.copies.result.get().is_some() {
            let copies = self.copies.clone();
            filemar_ui_base::worker::detach("zip-drag-clean", move || copies.remove_temp());
        }
    }
}
