//! Folder sizes: total bytes, files and folders below a folder, computed on demand (the file list keeps the results
//! for the folder it shows). Hidden and system items count; linked folders count as one folder but are not entered,
//! except cloud folders (`DirReader::enter_link`). The walk stays on the folder's file system: another one mounted
//! below counts as a folder and is not entered, and a file system with invented file sizes adds no bytes
//! ([`crate::listing::Volumes`]). A file with several names (hard links) adds its bytes once; the size on disk
//! adds what the files take on the drive (whole blocks, nothing for a cloud placeholder), where the reader knows it.
//! Folders that cannot be read are counted, so the totals can say they are a minimum.

use crate::control::{Cancelled, Control};
use crate::listing::{DirReader, HardLinkId, ItemMeta};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// The totals of files and folders. The default is nothing counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderSize {
    pub bytes: u64,
    /// Bytes the files take on the drive; `None` once the reader did not know it for one of them.
    pub allocated: Option<u64>,
    pub files: u64,
    pub folders: u64,
    /// Folders whose contents could not be read (wholly or in part): the other totals leave them out.
    pub unreadable: u64,
}

impl FolderSize {
    pub const EMPTY: FolderSize = FolderSize { bytes: 0, allocated: Some(0), files: 0, folders: 0, unreadable: 0 };

    /// Adds the bytes of a file (its size and what it takes on the drive), not the file itself.
    pub fn add_bytes(&mut self, meta: &ItemMeta) {
        self.bytes += meta.size;
        self.allocated = self.allocated.zip(meta.allocated).map(|(total, file)| total + file);
    }
}

impl Default for FolderSize {
    fn default() -> Self {
        FolderSize::EMPTY
    }
}

impl std::ops::Add for FolderSize {
    type Output = FolderSize;

    fn add(self, other: FolderSize) -> FolderSize {
        FolderSize {
            bytes: self.bytes + other.bytes,
            allocated: self.allocated.zip(other.allocated).map(|(a, b)| a + b),
            files: self.files + other.files,
            folders: self.folders + other.folders,
            unreadable: self.unreadable + other.unreadable,
        }
    }
}

/// Computes the size of `root`. `progress` receives the running totals about every 250 ms.
pub fn compute(
    root: &Path,
    reader: &dyn DirReader,
    control: &Control,
    progress: &mut dyn FnMut(FolderSize),
) -> Result<FolderSize, Cancelled> {
    let volumes = reader.volumes(root);
    let mut total = FolderSize::default();
    // Files with several names seen so far (only those: a set of every file would cost memory for nothing).
    let mut linked: HashSet<HardLinkId> = HashSet::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    let mut last_report = Instant::now();
    while let Some(dir) = stack.pop() {
        control.checkpoint()?;
        let read = reader.read_dir(&dir, &mut |name, meta| {
            if meta.kind.is_folder() {
                total.folders += 1;
                let path = dir.join(name);
                if volumes.enters(reader, &path, meta.attrs) {
                    stack.push(path);
                }
            } else {
                total.files += 1;
                if !volumes.no_sizes && meta.hard_link_id.is_none_or(|id| linked.insert(id)) {
                    total.add_bytes(&meta);
                }
            }
        });
        if read.is_err() {
            total.unreadable += 1;
        }
        if last_report.elapsed() >= PROGRESS_INTERVAL {
            progress(total);
            last_report = Instant::now();
        }
    }
    Ok(total)
}
