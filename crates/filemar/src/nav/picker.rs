//! Subfolders of a folder for the breadcrumb's picker, read on a worker thread (never on the UI thread) and
//! sorted naturally. The last result is kept, so opening the same picker again shows it at once.

use filemar_core::listing::Listing;
use filemar_core::listing::sort::natural_cmp;
use filemar_platform::Platform;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

pub enum Subfolders {
    Loading,
    Ready(Vec<String>),
    Failed(String),
}

#[derive(Default)]
pub struct Picker {
    folder: PathBuf,
    hidden: bool,
    result: Option<Subfolders>,
    rx: Option<Receiver<Subfolders>>,
}

impl Picker {
    /// Subfolders of `folder` (requested in the background on first use).
    pub fn get(
        &mut self,
        folder: &Path,
        hidden: bool,
        platform: &'static dyn Platform,
        ctx: &egui::Context,
    ) -> &Subfolders {
        if self.folder != folder || self.hidden != hidden || self.result.is_none() {
            self.folder = folder.to_path_buf();
            self.hidden = hidden;
            self.result = Some(Subfolders::Loading);
            self.rx = Some(spawn(folder.to_path_buf(), hidden, platform, ctx.clone()));
        }
        if let Some(rx) = &self.rx
            && let Ok(result) = rx.try_recv()
        {
            self.result = Some(result);
            self.rx = None;
        }
        self.result.as_ref().unwrap_or(&Subfolders::Loading)
    }
}

fn spawn(folder: PathBuf, hidden: bool, platform: &'static dyn Platform, ctx: egui::Context) -> Receiver<Subfolders> {
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new().name("subfolders".into()).spawn(move || {
        let mut listing = Listing::default();
        let read = platform.dir_reader().read_dir(&folder, &mut |name, meta| listing.push_os(name, meta));
        let result = match read {
            Ok(()) => {
                let mut dirs: Vec<usize> = (0..listing.len())
                    .filter(|&i| listing.item(i).is_dir() && (hidden || !listing.item(i).is_hidden()))
                    .collect();
                dirs.sort_by(|&a, &b| natural_cmp(listing.lower(a), listing.lower(b)));
                Subfolders::Ready(dirs.into_iter().map(|i| listing.name(i).to_owned()).collect())
            }
            Err(e) => Subfolders::Failed(filemar_core::tf!("Cannot read this folder: {}", e)),
        };
        if tx.send(result).is_ok() {
            ctx.request_repaint();
        }
    });
    rx
}
