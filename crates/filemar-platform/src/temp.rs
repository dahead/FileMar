//! filemar's temporary files: one folder per process, `<temp>/filemar-<pid>-<random>`, that only this user can
//! enter and that is removed when filemar exits. Items extracted from archives and dropped virtual files go
//! there, so they neither stay behind nor can be read (or planted) by other users of the machine.

use crate::temp_folder as sys;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The folder once it exists.
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// This process' temporary folder, created on first use (also after [`remove`]); later calls do not touch the
/// disk.
pub fn dir() -> io::Result<PathBuf> {
    let mut slot = DIR.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = slot.as_ref() {
        return Ok(dir.clone());
    }
    static SWEPT: std::sync::Once = std::sync::Once::new();
    let dir = create_in(&std::env::temp_dir(), std::process::id())?;
    *slot = Some(dir.clone());
    SWEPT.call_once(|| {
        // What processes that crashed left behind; it can be large, so not on the caller's time.
        let _ = std::thread::Builder::new().name("temp-sweep".into()).spawn(|| sweep(&std::env::temp_dir()));
    });
    Ok(dir)
}

/// The path of a new folder `<prefix>-<n>` in this process' temporary folder; the caller creates it.
pub fn subfolder(prefix: &str) -> io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    Ok(dir()?.join(format!("{prefix}-{}", NEXT.fetch_add(1, Ordering::Relaxed))))
}

/// Removes the folder with everything in it; called when filemar exits.
pub fn remove() {
    let dir = DIR.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(dir) = dir {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn create_in(base: &Path, pid: u32) -> io::Result<PathBuf> {
    // The name cannot be guessed, and an existing folder is never reused: nobody can prepare it.
    for _ in 0..4 {
        let dir = base.join(format!("{}-{pid}-{:016x}", filemar_core::APP_NAME, random_u64()));
        match sys::create_private(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Removes the temporary folders of filemar processes that no longer run.
fn sweep(base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(owner_pid) else { continue };
        if pid != std::process::id() && !sys::process_runs(pid) && sys::is_own_folder(&entry.path()) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_of_gone_processes_are_swept() {
        let base = tempfile::tempdir().unwrap();
        // A process id above the kernel's limit: never running.
        let gone = create_in(base.path(), 0x7fff_fff0).unwrap();
        std::fs::write(gone.join("private.txt"), b"x").unwrap();
        let running = create_in(base.path(), std::process::id()).unwrap();
        let other = base.path().join("filemar-headless");
        std::fs::create_dir(&other).unwrap();
        assert_ne!(create_in(base.path(), 1).unwrap(), create_in(base.path(), 1).unwrap());
        sweep(base.path());
        assert!(!gone.exists());
        assert!(running.is_dir() && other.is_dir());
    }

    #[test]
    fn only_own_names_carry_a_process_id() {
        assert_eq!(owner_pid("filemar-4711-0123456789abcdef"), Some(4711));
        assert_eq!(owner_pid("filemar-bench-100k"), None);
        assert_eq!(owner_pid("filemar-4711-xyz"), None);
        assert_eq!(owner_pid("other-4711-0123456789abcdef"), None);
    }

    #[test]
    fn the_folder_comes_back_after_remove() {
        let first = dir().unwrap();
        let sub = subfolder("zip").unwrap();
        assert!(sub.starts_with(&first) && !sub.exists());
        assert_ne!(sub, subfolder("zip").unwrap());
        remove();
        assert!(!first.exists());
        let second = dir().unwrap();
        assert!(second.is_dir() && second != first);
        remove();
    }
}
