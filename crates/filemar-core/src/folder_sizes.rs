//! Folder sizes: total bytes, files and folders below a folder, computed on demand (the file list keeps the results
//! for the folder it shows). Hidden and system items count; linked folders count as one folder but are not entered,
//! except cloud folders (`DirReader::enter_link`). The walk stays on the folder's file system: another one mounted
//! below counts as a folder and is not entered, and a file system with invented file sizes adds no bytes
//! ([`crate::dir_reader::Volumes`]).

use crate::control::{Cancelled, Control};
use crate::dir_reader::DirReader;
use crate::listing::ATTR_DIRECTORY;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderSize {
    pub bytes: u64,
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
                if !volumes.no_sizes {
                    total.bytes += meta.size;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dir_reader::StdDirReader;
    use std::fs;

    #[test]
    fn counts_everything_below() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("a/b")).unwrap();
        fs::write(d.join("x"), [0u8; 10]).unwrap();
        fs::write(d.join("a/.hidden"), [0u8; 5]).unwrap();
        fs::write(d.join("a/b/y"), [0u8; 7]).unwrap();
        let size = compute(d, &StdDirReader, &Control::new(), &mut |_| {}).unwrap();
        assert_eq!(size, FolderSize { bytes: 22, files: 3, folders: 2 });
    }

    #[test]
    fn cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let control = Control::new();
        control.cancel();
        assert_eq!(compute(dir.path(), &StdDirReader, &control, &mut |_| {}), Err(Cancelled));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_counted_not_entered() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir(d.join("real")).unwrap();
        fs::write(d.join("real/f"), [0u8; 4]).unwrap();
        std::os::unix::fs::symlink(d.join("real"), d.join("link")).unwrap();
        let size = compute(d, &StdDirReader, &Control::new(), &mut |_| {}).unwrap();
        assert_eq!(size, FolderSize { bytes: 4, files: 1, folders: 2 });
    }

    /// A reader that knows of a mount point, of invented sizes and of a cloud folder behind a link.
    struct Mounted {
        volumes: crate::dir_reader::Volumes,
        cloud: PathBuf,
    }

    impl DirReader for Mounted {
        fn read_dir(
            &self,
            dir: &Path,
            visit: &mut dyn FnMut(&std::ffi::OsStr, crate::listing::ItemMeta),
        ) -> std::io::Result<()> {
            StdDirReader.read_dir(dir, &mut |name, mut meta| {
                if dir.join(name) == self.cloud {
                    meta.attrs |= crate::listing::ATTR_REPARSE;
                }
                visit(name, meta)
            })
        }

        fn volumes(&self, _root: &Path) -> crate::dir_reader::Volumes {
            self.volumes.clone()
        }

        fn enter_link(&self, path: &Path) -> bool {
            path == self.cloud
        }
    }

    /// `/proc` measured 128 TB, a walk went into every mounted disk and share, and OneDrive counted as empty.
    #[test]
    fn other_file_systems_stay_out_and_cloud_folders_count() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for folder in ["mounted", "cloud", "plain"] {
            fs::create_dir(d.join(folder)).unwrap();
            fs::write(d.join(folder).join("f"), [0u8; 8]).unwrap();
        }
        let mut reader = Mounted { volumes: Default::default(), cloud: d.join("cloud") };
        reader.volumes.mount_points.insert(d.join("mounted"));
        let size = compute(d, &reader, &Control::new(), &mut |_| {}).unwrap();
        assert_eq!(size, FolderSize { bytes: 16, files: 2, folders: 3 }, "the mount point is a folder, not entered");
        let tree = crate::disk_usage::scan(d, &reader, &Control::new(), &mut |_| {}).unwrap();
        assert_eq!((tree.nodes[0].size, tree.nodes[0].files), (16, 2));

        reader.volumes.no_sizes = true;
        let size = compute(d, &reader, &Control::new(), &mut |_| {}).unwrap();
        assert_eq!(size, FolderSize { bytes: 0, files: 2, folders: 3 }, "invented sizes do not count");
        let tree = crate::disk_usage::scan(d, &reader, &Control::new(), &mut |_| {}).unwrap();
        assert_eq!((tree.nodes[0].size, tree.nodes[0].files), (0, 2));
    }
}
