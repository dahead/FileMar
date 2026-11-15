//! Subfolders of a folder for the breadcrumb's picker and the address completion, read on the background executor
//! (never on the UI thread) and sorted naturally. The last result is kept, so opening the same picker again shows
//! it at once – and reads the folder again, since nothing tells the picker that a folder changed.

use filemar_core::listing::Listing;
use filemar_core::listing::sort::natural_cmp;
use filemar_platform::Platform;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Subfolders {
    Ready(Arc<Vec<String>>),
    Failed(String),
}

#[derive(Default)]
pub struct Picker {
    last: Option<(PathBuf, bool, Subfolders)>,
    /// The chevron whose picker is open (index of its crumb) and its folder.
    pub open: Option<(usize, PathBuf)>,
}

impl Picker {
    /// The cached subfolders of `folder`, if they were read last.
    pub fn cached(&self, folder: &Path, hidden: bool) -> Option<Subfolders> {
        self.last.as_ref().filter(|(f, h, _)| f == folder && *h == hidden).map(|(_, _, s)| s.clone())
    }

    pub fn store(&mut self, folder: PathBuf, hidden: bool, result: Subfolders) {
        self.last = Some((folder, hidden, result));
    }
}

/// Reads the subfolder names of `folder` (blocking: call it from the background executor).
pub fn read(folder: &Path, hidden: bool, platform: &dyn Platform) -> Subfolders {
    let mut listing = Listing::default();
    let read = platform.dir_reader().read_dir(folder, &mut |name, meta| listing.push_os(name, meta));
    match read {
        Ok(()) => {
            let mut dirs: Vec<usize> = (0..listing.len())
                .filter(|&i| listing.item(i).is_dir() && (hidden || !listing.item(i).is_hidden()))
                .collect();
            dirs.sort_by(|&a, &b| natural_cmp(listing.lower(a), listing.lower(b)));
            Subfolders::Ready(Arc::new(dirs.into_iter().map(|i| listing.name(i).to_owned()).collect()))
        }
        Err(e) => Subfolders::Failed(filemar_core::tf!("Cannot read this folder: {}", e)),
    }
}
