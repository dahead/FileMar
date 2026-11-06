//! Reads a folder on a worker thread and streams it to the UI in batches: a small first batch so the first rows
//! appear within milliseconds, then large batches. Dropping the [`Loader`] cancels the read.

use filemar_core::dir_reader::DirReader;
use filemar_core::listing::Listing;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const FIRST_BATCH: usize = 512;
const BATCH: usize = 16 * 1024;

pub enum Msg {
    Batch(Listing),
    /// The read finished; `Err` holds a message for the user.
    Done(Result<(), String>),
}

pub struct Loader {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
}

impl Loader {
    pub fn start(folder: PathBuf, reader: Arc<dyn DirReader>, ctx: egui::Context) -> Loader {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let spawned = std::thread::Builder::new().name("list-folder".into()).spawn(move || {
            let mut batch = Listing::with_capacity(FIRST_BATCH);
            let mut limit = FIRST_BATCH;
            let result = reader.read_dir(&folder, &mut |name, meta| {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                batch.push_os(name, meta);
                if batch.len() >= limit {
                    limit = BATCH;
                    let full = std::mem::replace(&mut batch, Listing::with_capacity(BATCH));
                    if tx.send(Msg::Batch(full)).is_ok() {
                        ctx.request_repaint();
                    }
                }
            });
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if !batch.is_empty() {
                let _ = tx.send(Msg::Batch(batch));
            }
            let _ = tx.send(Msg::Done(result.map_err(|e| describe(&e))));
            ctx.request_repaint();
        });
        if let Err(e) = spawned {
            let (tx, rx2) = channel();
            let _ = tx.send(Msg::Done(Err(format!("Cannot start reading the folder: {e}"))));
            return Loader { rx: rx2, cancel };
        }
        Loader { rx, cancel }
    }

    /// The next message, `None` if nothing is waiting.
    pub fn poll(&self) -> Option<Msg> {
        match self.rx.try_recv() {
            Ok(msg) => Some(msg),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Msg::Done(Err("Reading the folder stopped unexpectedly".into()))),
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// A user-facing message for a failed folder read: what happened, in plain words.
fn describe(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "This folder does not exist (any more).".into(),
        std::io::ErrorKind::PermissionDenied => "You do not have permission to open this folder.".into(),
        _ => format!("The folder cannot be read: {e}"),
    }
}
