//! The indexes of the archives opened last, so moving between folders of a compressed tar (which has to be read
//! from the start) does not read the whole archive again. An entry is valid while the file's stamp stays the same.

use super::index::ArchiveIndex;
use crate::path::FolderFormat;
use crate::stamp::FileStamp;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Archives kept (the indexes are small: a path and a few numbers per entry).
const KEEP: usize = 4;

/// The index of one archive file, read when the file had this stamp.
struct Cached {
    file: PathBuf,
    stamp: FileStamp,
    index: Arc<ArchiveIndex>,
}

/// The last [`KEEP`] indexes, newest first. Process-wide because every tab and job reading the same archive profits
/// and the readers run on worker threads without a context.
static CACHE: Mutex<Vec<Cached>> = Mutex::new(Vec::new());

/// [`ArchiveIndex::open`], from the cache when the archive did not change. Blocking: call it from a worker.
pub fn open_cached(
    archive: &Path,
    format: FolderFormat,
    control: &crate::control::Control,
) -> io::Result<Arc<ArchiveIndex>> {
    let stamp = FileStamp::read(archive)?;
    if let Some(hit) = lock().iter().find(|c| c.file == archive && c.stamp == stamp).map(|c| c.index.clone()) {
        return Ok(hit);
    }
    let index = Arc::new(ArchiveIndex::open(archive, format, control)?);
    let mut cache = lock();
    cache.retain(|c| c.file != archive);
    cache.insert(0, Cached { file: archive.to_path_buf(), stamp, index: index.clone() });
    cache.truncate(KEEP);
    Ok(index)
}

fn lock() -> std::sync::MutexGuard<'static, Vec<Cached>> {
    CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
