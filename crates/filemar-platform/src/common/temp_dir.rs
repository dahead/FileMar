//! filemar's temporary files: one folder per process, `<temp>/filemar-<pid>-<random>`, that only this user can
//! enter and that is removed when filemar exits. Items extracted from archives and dropped virtual files go
//! there, so they neither stay behind nor can be read (or planted) by other users of the machine. What differs
//! between the systems comes in as [`TempRules`] (each adapter's `temp_folder`).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The system's part of the temporary folder.
pub(crate) trait TempRules: Sync {
    /// Creates `dir` so that only this user can enter it; fails when it exists.
    fn create_private(&self, dir: &Path) -> io::Result<()>;
    /// Process `pid` still runs (when that cannot be told: `true`).
    fn process_runs(&self, pid: u32) -> bool;
    /// A real folder (not a link or junction) of this user: safe to remove with its contents.
    fn is_own_folder(&self, path: &Path) -> bool;
}

/// The folder once it exists.
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// This process' temporary folder, created on first use (also after [`remove`]); later calls do not touch the
/// disk.
pub(crate) fn dir(sys: &'static dyn TempRules) -> io::Result<PathBuf> {
    let mut slot = DIR.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = slot.as_ref() {
        return Ok(dir.clone());
    }
    // Run once per process: what crashed processes left is swept at the first use of the folder.
    static SWEPT: std::sync::Once = std::sync::Once::new();
    let dir = create_in(sys, &std::env::temp_dir(), std::process::id())?;
    *slot = Some(dir.clone());
    SWEPT.call_once(|| {
        // What processes that crashed left behind; it can be large, so not on the caller's time.
        let swept =
            std::thread::Builder::new().name("temp-sweep".into()).spawn(move || sweep(sys, &std::env::temp_dir()));
        if let Err(e) = swept {
            super::diagnostic(format_args!("filemar: cannot start the temp-sweep thread: {e}"));
        }
    });
    Ok(dir)
}

/// The path of a new folder `<prefix>-<n>` in this process' temporary folder; the caller creates it.
pub(crate) fn subfolder(sys: &'static dyn TempRules, prefix: &str) -> io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU32, Ordering};
    // Counted here only; process-wide so no two subfolders share a name.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    Ok(dir(sys)?.join(format!("{prefix}-{}", NEXT.fetch_add(1, Ordering::Relaxed))))
}

/// Removes the folder with everything in it; called when filemar exits.
pub(crate) fn remove() {
    let dir = DIR.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(dir) = dir {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn create_in(sys: &dyn TempRules, base: &Path, pid: u32) -> io::Result<PathBuf> {
    // The name cannot be guessed, and an existing folder is never reused: nobody can prepare it.
    for _ in 0..4 {
        let dir = base.join(format!("{}-{pid}-{:016x}", filemar_core::APP_NAME, random_u64()));
        match sys.create_private(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Removes the temporary folders of filemar processes that no longer run.
fn sweep(sys: &dyn TempRules, base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(owner_pid) else { continue };
        if pid != std::process::id() && !sys.process_runs(pid) && sys.is_own_folder(&entry.path()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// The process id in a folder name made by [`create_in`].
fn owner_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix(filemar_core::APP_NAME)?.strip_prefix('-')?;
    let (pid, random) = rest.split_once('-')?;
    (random.len() == 16 && random.bytes().all(|b| b.is_ascii_hexdigit())).then_some(())?;
    pid.parse().ok()
}

/// A number nobody can guess: std's per-process random hash keys over the time.
fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    hasher.write_u128(now.as_nanos());
    hasher.finish()
}
