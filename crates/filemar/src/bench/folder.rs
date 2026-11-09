//! The test folder of the benchmark: 100,000 empty files with a few extensions, created once on a worker and
//! reused by later runs.

use super::log::append_log;
use std::path::{Path, PathBuf};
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

/// Logs a progress line every this many files while creating the folder.
const PROGRESS_EVERY: usize = 10_000;

/// Creates (or finds) the folder on a worker; creating it is logged to `log` as it goes (it can take minutes, e.g.
/// with a virus scanner looking at every new file).
pub fn prepare(log: PathBuf) -> Receiver<Result<PathBuf, String>> {
    let (tx, rx) = channel();
    let folder = path();
    let _ = std::thread::Builder::new().name("bench-folder".into()).spawn(move || {
        let _ = tx.send(create(&folder, &log).map(|()| folder).map_err(|e| e.to_string()));
    });
    rx
}

fn create(folder: &Path, log: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    if std::fs::read_dir(folder)?.take(FILES + 1).count() == FILES {
        return Ok(());
    }
    append_log(log, &format!("Creating the test folder {} ({FILES} files, only once) ...\n", folder.display()));
    let started = std::time::Instant::now();
    for i in 0..FILES {
        let ext = EXTENSIONS[i % EXTENSIONS.len()];
        // `create_new` instead of a stat per file: files of an interrupted run stay as they are.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(folder.join(format!("file {i:06}.{ext}"))) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        if (i + 1) % PROGRESS_EVERY == 0 {
            append_log(log, &format!("  {} / {FILES} files, {:.0} s\n", i + 1, started.elapsed().as_secs_f64()));
        }
    }
    append_log(log, "\n");
    Ok(())
}
