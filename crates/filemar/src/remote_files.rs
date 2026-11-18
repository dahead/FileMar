//! Local copies of files on servers, for what needs a file on this computer: the preview (kept and reused while
//! the file on the server stays the same) and opening a file (a fresh copy per open, watched for changes,
//! `app/remote_edit.rs`). They live in filemar's own temporary folder, closed to other users and removed at exit;
//! a copy keeps the file's name, so applications see the right type.

use filemar_core::control::Control;
use filemar_core::file_ops::{OpKind, OpRequest, Progress};
use filemar_core::remote::{RemoteHub as _, RemotePath};
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

/// Largest file the preview downloads.
pub const PREVIEW_MAX: u64 = 32 * 1024 * 1024;

/// The cached preview copy of the server file `path` (downloaded when missing or changed); `Ok(None)` when the
/// file is larger than `max`. Blocking: workers only.
pub fn preview_copy(path: &Path, max: u64) -> io::Result<Option<PathBuf>> {
    let remote = RemotePath::parse(path).ok_or(io::ErrorKind::InvalidInput)?;
    let fs = filemar_remote::hub().connect(&remote.server)?;
    let meta = fs.stat(&remote.path)?.meta;
    if meta.size > max {
        return Ok(None);
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    (meta.size, meta.modified).hash(&mut h);
    let folder = filemar_platform::temp::dir()?.join("remote-preview").join(format!("{:016x}", h.finish()));
    let copy = folder.join(remote.name());
    if copy.is_file() {
        return Ok(Some(copy));
    }
    download(&[path.to_path_buf()], &folder)?;
    Ok(Some(copy))
}

/// Fresh copies of the server files `paths` in a new temporary folder, in the order given. Blocking.
pub fn open_copies(paths: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let folder = filemar_platform::temp::subfolder("remote")?;
    download(paths, &folder)?;
    Ok(paths.iter().filter_map(|p| p.file_name()).map(|n| folder.join(n)).collect())
}

/// Downloads `paths` into `folder` (created) with the transfer engine.
fn download(paths: &[PathBuf], folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let request = OpRequest { kind: OpKind::Copy, sources: paths.to_vec(), target: Some(folder.to_path_buf()) };
    let answer = filemar_core::file_ops::FixedDecision(filemar_core::file_ops::Resolution::Replace);
    let outcome = filemar_core::remote::transfer::run(
        &request,
        filemar_remote::hub(),
        &answer,
        &Control::new(),
        &Progress::default(),
    );
    match outcome.errors.first() {
        Some(e) => Err(io::Error::other(format!("{}: {}", e.path.display(), e.message))),
        None => Ok(()),
    }
}
