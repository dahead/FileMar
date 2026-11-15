//! The media facts of a folder's items as cell texts: only files with a media extension are looked at (the others
//! cost nothing but the folder's enumeration), and a file whose size and modification time did not change since it
//! was read is not read again – also one without facts (a damaged file), which keeps empty texts. The cells of the
//! folders seen last are kept.

use crate::media;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::Metadata;
use std::path::Path;
use std::time::SystemTime;

/// Folders whose cells are kept.
const FOLDERS_KEPT: usize = 64;

/// What one file showed (both texts empty: nothing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    size: u64,
    modified: Option<SystemTime>,
    /// "1920 × 1080".
    pub dimensions: String,
    /// "1:02:03" or "2:03".
    pub duration: String,
}

/// The cells of one folder by item name (sorted, so what goes to filemar does not change order between parts).
pub type Cells = BTreeMap<String, Cell>;

#[derive(Default)]
pub struct Cache {
    folders: HashMap<String, Cells>,
    /// Least recently used first.
    order: VecDeque<String>,
}

impl Cache {
    /// The kept cells of `folder` (marked as used last).
    pub fn take(&mut self, folder: &str) -> Cells {
        self.order.retain(|f| f != folder);
        self.folders.remove(folder).unwrap_or_default()
    }

    /// Keeps the cells of `folder`; the folder used least recently goes when too many are kept.
    pub fn put(&mut self, folder: String, cells: Cells) {
        if self.order.len() >= FOLDERS_KEPT
            && let Some(old) = self.order.pop_front()
        {
            self.folders.remove(&old);
        }
        self.order.push_back(folder.clone());
        self.folders.insert(folder, cells);
    }
}

/// The lowercase extension of `name` when files of that kind have media facts.
pub fn media_extension(name: &str) -> Option<String> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    media::has_media_info(&ext).then_some(ext)
}

/// Brings the cell of `name` in `folder` up to date with the file (`meta`: its metadata, if known): kept when size
/// and time are unchanged, read again otherwise, removed when the file is gone or is not on the disk (a cloud file
/// that reading would download).
pub fn update(cells: &mut Cells, folder: &Path, name: &str, meta: Option<Metadata>) {
    let path = folder.join(name);
    let Some(ext) = media_extension(name) else {
        cells.remove(name);
        return;
    };
    let meta = match meta {
        Some(meta) => meta,
        None => match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(_) => {
                cells.remove(name);
                return;
            }
        },
    };
    if !meta.is_file() || cloud_only(&meta) {
        cells.remove(name);
        return;
    }
    let (size, modified) = (meta.len(), meta.modified().ok());
    if cells.get(name).is_some_and(|c| c.size == size && c.modified == modified) {
        return;
    }
    let info = media::read(&path, &ext);
    let dimensions = info.dimensions.map(|(w, h)| format!("{w} × {h}")).unwrap_or_default();
    let mut duration = String::new();
    if let Some(seconds) = info.duration {
        media::format_duration(seconds, &mut duration);
    }
    cells.insert(name.to_owned(), Cell { size, modified, dimensions, duration });
}

/// The texts of `cells` for filemar's fields [`crate::DIMENSIONS`] and [`crate::DURATION`], items named by their
/// full paths below `folder`; none for files without facts.
pub fn values<'a>(folder: &Path, cells: &'a Cells) -> [Vec<(String, &'a str)>; 2] {
    let (mut dimensions, mut durations) = (Vec::new(), Vec::new());
    for (name, cell) in cells {
        let path = || folder.join(name).to_string_lossy().into_owned();
        if !cell.dimensions.is_empty() {
            dimensions.push((path(), cell.dimensions.as_str()));
        }
        if !cell.duration.is_empty() {
            durations.push((path(), cell.duration.as_str()));
        }
    }
    [dimensions, durations]
}

/// A placeholder of a cloud file (OneDrive and the like): its content is not on the disk.
#[cfg(windows)]
fn cloud_only(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x40000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
fn cloud_only(_meta: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(width.to_be_bytes());
        b.extend(height.to_be_bytes());
        b.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    #[test]
    fn reads_media_files_and_drops_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.png"), png(640, 480)).unwrap();
        std::fs::write(dir.path().join("b.txt"), "text").unwrap();
        std::fs::write(dir.path().join("c.png"), "not a png").unwrap();
        let mut cells = Cells::new();
        for name in ["a.png", "b.txt", "c.png", "gone.png"] {
            update(&mut cells, dir.path(), name, None);
        }
        assert_eq!(cells.keys().collect::<Vec<_>>(), ["a.png", "c.png"]);
        let a = dir.path().join("a.png").to_string_lossy().into_owned();
        assert_eq!(values(dir.path(), &cells), [vec![(a, "640 × 480")], vec![]]);
        std::fs::write(dir.path().join("a.png"), png(800, 600)).unwrap();
        update(&mut cells, dir.path(), "a.png", None);
        assert_eq!(cells["a.png"].dimensions, "800 × 600");
        std::fs::remove_file(dir.path().join("a.png")).unwrap();
        update(&mut cells, dir.path(), "a.png", None);
        assert_eq!(cells.keys().collect::<Vec<_>>(), ["c.png"]);
    }

    #[test]
    fn the_cache_forgets_the_oldest_folder() {
        let mut cache = Cache::default();
        for i in 0..=FOLDERS_KEPT {
            cache.put(format!("/f{i}"), Cells::new());
        }
        assert!(!cache.folders.contains_key("/f0"));
        assert!(cache.folders.contains_key("/f1"));
        let _ = cache.take("/f1");
        assert!(!cache.order.contains(&"/f1".to_owned()));
    }
}
