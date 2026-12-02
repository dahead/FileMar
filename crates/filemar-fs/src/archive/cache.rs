//! The indexes of the archives opened last, so moving between folders of a compressed tar (which has to be read
//! from the start) does not read the whole archive again. An entry is valid while the file's size and modification
//! time stay the same.

use super::index::ArchiveIndex;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Archives kept (the indexes are small: a path and a few numbers per entry).
const KEEP: usize = 4;

type Key = (PathBuf, u64, Option<SystemTime>);

/// The last [`KEEP`] indexes, newest last. Process-wide because every tab and job reading the same archive profits
/// and the readers run on worker threads without a context.
static CACHE: Mutex<Vec<(Key, Arc<ArchiveIndex>)>> = Mutex::new(Vec::new());

/// [`ArchiveIndex::open`], from the cache when the archive did not change. Blocking: call it from a worker.
pub fn open_cached(archive: &Path, control: &crate::control::Control) -> io::Result<Arc<ArchiveIndex>> {
    let meta = std::fs::metadata(archive)?;
    let key: Key = (archive.to_path_buf(), meta.len(), meta.modified().ok());
    if let Some(hit) = lock().iter().find(|(k, _)| *k == key).map(|(_, index)| index.clone()) {
        return Ok(hit);
    }
    let index = Arc::new(ArchiveIndex::open(archive, control)?);
    let mut cache = lock();
    cache.retain(|(k, _)| k.0 != key.0);
    cache.insert(0, (key, index.clone()));
    cache.truncate(KEEP);
    Ok(index)
}

fn lock() -> std::sync::MutexGuard<'static, Vec<(Key, Arc<ArchiveIndex>)>> {
    CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
