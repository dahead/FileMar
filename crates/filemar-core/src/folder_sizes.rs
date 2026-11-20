//! Folder sizes: total bytes, files and folders below a folder, computed on demand (the file list keeps the results
//! for the folder it shows). Hidden and system items count; linked folders count as one folder but are not entered,
//! except cloud folders (`DirReader::enter_link`). The walk stays on the folder's file system: another one mounted
//! below counts as a folder and is not entered, and a file system with invented file sizes adds no bytes
//! ([`crate::dir_reader::Volumes`]). A file with several names (hard links) adds its bytes once; the size on disk
//! adds what the files take on the drive (whole blocks, nothing for a cloud placeholder), where the reader knows it.

use crate::control::{Cancelled, Control};
use crate::dir_reader::DirReader;
use crate::listing::ATTR_DIRECTORY;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderSize {
    pub bytes: u64,
    /// Bytes the files take on the drive; 0 where the reader does not know it.
    pub allocated: u64,
    pub files: u64,
    pub folders: u64,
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
    let mut linked: HashSet<u64> = HashSet::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    let mut last_report = Instant::now();
    while let Some(dir) = stack.pop() {
        control.checkpoint()?;
        // Unreadable folders are ignored.
        let _ = reader.read_dir(&dir, &mut |name, meta| {
            if meta.attrs & ATTR_DIRECTORY != 0 {
                total.folders += 1;
                let path = dir.join(name);
                if volumes.enters(reader, &path, meta.attrs) {
                    stack.push(path);
                }
            } else {
                total.files += 1;
                if !volumes.no_sizes && (meta.hard_link_id == 0 || linked.insert(meta.hard_link_id)) {
                    total.bytes += meta.size;
                    total.allocated += meta.allocated;
                }
            }
        });
        if last_report.elapsed() >= PROGRESS_INTERVAL {
            progress(total);
            last_report = Instant::now();
        }
    }
    Ok(total)
}
