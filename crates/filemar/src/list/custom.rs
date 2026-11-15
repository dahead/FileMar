//! Running custom commands (`filemar_core::custom_commands`) on the list's selection or folder.

use super::FileList;
use super::receive::Async;
use crate::tasks::{TaskProgress, Tasks};
use filemar_core::hash::HashAlgorithm;
use filemar_core::tf;
use gpui::Context;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// How often a hashing worker wakes the window to move the card's bar.
const WAKE_EVERY: Duration = Duration::from_millis(100);

/// Marks the task finished however the worker ends, so its card never stays behind.
struct Finish(Arc<TaskProgress>);

impl Drop for Finish {
    fn drop(&mut self) {
        self.0.finished.store(true, Ordering::Relaxed);
    }
}

impl FileList {
    /// Number of selected files (not folders) – the ones "Copy hash" hashes.
    pub fn selected_files(&self) -> usize {
        self.sel.in_order(&self.view).filter(|&i| !self.listing.item(i as usize).is_dir()).count()
    }

    /// Computes the hashes of the selected files on a worker and copies them (one file: the hash alone; several:
    /// `hash  name` lines like `sha256sum`). A card at the bottom of the window shows the progress and can cancel
    /// it; files that cannot be read are left out and named in the status bar.
    pub fn copy_hashes(&mut self, algorithm: HashAlgorithm, cx: &mut Context<Self>) {
        let files: Vec<(PathBuf, u64)> = self
            .sel
            .in_order(&self.view)
            .filter(|&i| !self.listing.item(i as usize).is_dir())
            .map(|i| (self.item_path(i as usize), self.listing.item(i as usize).size))
            .collect();
        if files.is_empty() || self.is_read_only() {
            return;
        }
        let (progress, control) = Tasks::start(cx.entity_id(), tf!("Calculating {} …", algorithm.name()), cx);
        progress.total.store(files.iter().map(|(_, size)| size).sum(), Ordering::Relaxed);
        cx.notify();
        let send = self.sender();
        let _ = std::thread::Builder::new().name("copy-hash".into()).spawn(move || {
            let _finish = Finish(progress.clone());
            let count = files.len();
            let (mut text, mut copied, mut failed) = (String::new(), 0usize, Vec::<(String, String)>::new());
            let (mut base, mut woke) = (0u64, Instant::now());
            for (n, (path, size)) in files.iter().enumerate() {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                progress.set_current(&if count == 1 {
                    name.clone()
                } else {
                    tf!("{} of {} – {}", n + 1, count, name)
                });
                let result = filemar_core::hash::file_hash(path, algorithm, &control, &mut |done| {
                    progress.done.store(base + done, Ordering::Relaxed);
                    if woke.elapsed() >= WAKE_EVERY {
                        woke = Instant::now();
                        send(Async::Wake);
                    }
                });
                base += size;
                progress.done.store(base, Ordering::Relaxed);
                match result {
                    _ if control.is_cancelled() => return send(Async::Status(tf!("{} cancelled", algorithm.name()))),
                    Ok(hex) if count == 1 => text = hex,
                    Ok(hex) => {
                        let _ = writeln!(text, "{hex}  {name}");
                        copied += 1;
                    }
                    Err(e) => failed.push((name, e.to_string())),
                }
            }
            send(hash_result(algorithm, count, copied, text, failed));
        });
    }
}

/// The message of a finished "Copy hash": the hashes for the clipboard when any file could be read.
fn hash_result(
    algorithm: HashAlgorithm,
    count: usize,
    copied: usize,
    text: String,
    failed: Vec<(String, String)>,
) -> Async {
    let name = algorithm.name();
    match failed.as_slice() {
        [] if count == 1 => Async::Copy { text, message: tf!("{} copied", name), error: false },
        [] => Async::Copy { text, message: tf!("{} of {} files copied", name, count), error: false },
        [(file, reason)] if count == 1 => Async::Error(tf!("Cannot read “{}”: {}", file, reason)),
        _ if copied == 0 => Async::Error(tf!("None of the {} files could be read", count)),
        [(file, _)] => Async::Copy {
            text,
            message: tf!("{} of {} files copied; “{}” could not be read", name, copied, file),
            error: true,
        },
        more => Async::Copy {
            text,
            message: tf!("{} of {} files copied; {} files could not be read", name, copied, more.len()),
            error: true,
        },
    }
}
