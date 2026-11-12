//! Copying one file with `std` alone ([`copy_portable`], the default of [`Files::copy_file`](super::Files)): a
//! read / write loop that reports every chunk, keeps times and permissions, and removes a partial target on error
//! or cancellation. The platforms use the loop ([`copy_data`]) where the system has no faster way.

use super::files::Tick;
use filetime::FileTime;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const CHUNK: usize = 1 << 20;

#[derive(Debug)]
pub enum CopyError {
    Cancelled,
    Io(io::Error),
}

impl From<io::Error> for CopyError {
    fn from(e: io::Error) -> Self {
        CopyError::Io(e)
    }
}

/// Copies the regular file `src` (`meta`) to the new file `dst` with its times and permissions.
pub fn copy_portable(src: &Path, dst: &Path, meta: &Metadata, tick: &mut Tick) -> Result<(), CopyError> {
    let mut input = File::open(src)?;
    let mut output = OpenOptions::new().write(true).create_new(true).open(dst)?;
    let result = copy_data(&mut input, &mut output, meta.len(), tick);
    drop(output);
    if let Err(e) = result {
        let _ = fs::remove_file(dst);
        return Err(e);
    }
    let atime = FileTime::from_last_access_time(meta);
    let mtime = FileTime::from_last_modification_time(meta);
    let _ = filetime::set_file_times(dst, atime, mtime);
    let _ = fs::set_permissions(dst, meta.permissions());
    Ok(())
}

/// Copies the rest of `input` (about `len` bytes) to `output` in chunks, with a `tick` per chunk.
pub fn copy_data(input: &mut File, output: &mut File, len: u64, tick: &mut Tick) -> Result<(), CopyError> {
    // Small files in one go; large files in 1 MB chunks with checkpoints.
    let mut buf = vec![0u8; CHUNK.min(len as usize).max(1)];
    let mut written = 0;
    loop {
        if !tick(written) {
            return Err(CopyError::Cancelled);
        }
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                written = 0;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        output.write_all(&buf[..n])?;
        written = n as u64;
    }
    output.flush()?;
    Ok(())
}

/// A free name next to `dest` for the copy that replaces it: the new content is complete before the old file goes.
pub(super) fn temp_sibling(dest: &Path) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    dest.with_file_name(format!(".filemar-{:x}-{n:x}.tmp", std::process::id()))
}

/// Removes a file or a link, also a link to a folder (a directory entry on Windows).
pub(super) fn remove_entry(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|e| fs::remove_dir(path).map_err(|_| e))
}
