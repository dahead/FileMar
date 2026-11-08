//! The test folder of the benchmark: 100,000 empty files with a few extensions, created once on a worker and
//! reused by later runs.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

pub const FILES: usize = 100_000;
const EXTENSIONS: [&str; 6] = ["txt", "jpg", "rs", "pdf", "md", "png"];

/// The folder: `FILEMAR_BENCH_DIR`, else `<temp>/filemar-bench-100k`.
pub fn path() -> PathBuf {
    std::env::var_os("FILEMAR_BENCH_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("filemar-bench-100k"))
}

/// Creates (or finds) the folder on a worker.
pub fn prepare() -> Receiver<Result<PathBuf, String>> {
    let (tx, rx) = channel();
    let folder = path();
    let _ = std::thread::Builder::new().name("bench-folder".into()).spawn(move || {
        let _ = tx.send(create(&folder).map(|()| folder).map_err(|e| e.to_string()));
    });
    rx
}

fn create(folder: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    if std::fs::read_dir(folder)?.take(FILES + 1).count() == FILES {
        return Ok(());
    }
    for i in 0..FILES {
        let ext = EXTENSIONS[i % EXTENSIONS.len()];
        let path = folder.join(format!("file {i:06}.{ext}"));
        if !path.exists() {
            std::fs::File::create(&path)?;
        }
    }
    Ok(())
}
