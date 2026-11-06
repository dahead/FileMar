//! Copying one file in chunks: pause and cancel are checked per chunk, progress is reported per chunk,
//! timestamps and the read-only flag are kept, and a partial target is removed on error or cancellation.

use super::Progress;
use crate::control::Control;
use filetime::FileTime;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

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

/// Copies `src` to `dst`. `replace` allows overwriting an existing `dst`; otherwise it must not exist.
pub fn copy_file(
    src: &Path,
    dst: &Path,
    replace: bool,
    control: &Control,
    progress: &Progress,
) -> Result<(), CopyError> {
    let mut input = File::open(src)?;
    let meta = input.metadata()?;
    if replace {
        clear_readonly(dst);
    }
    let mut options = OpenOptions::new();
    options.write(true);
    if replace {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    let mut output = options.open(dst)?;
    let result = copy_data(&mut input, &mut output, meta.len(), control, progress);
    drop(output);
    if let Err(e) = result {
        let _ = fs::remove_file(dst);
        return Err(e);
    }
    let atime = FileTime::from_last_access_time(&meta);
    let mtime = FileTime::from_last_modification_time(&meta);
    let _ = filetime::set_file_times(dst, atime, mtime);
    if meta.permissions().readonly() {
        let _ = fs::set_permissions(dst, meta.permissions());
    }
    Ok(())
}

fn copy_data(
    input: &mut File,
    output: &mut File,
    len: u64,
    control: &Control,
    progress: &Progress,
) -> Result<(), CopyError> {
    // Small files in one go; large files in 1 MB chunks with checkpoints.
    let mut buf = vec![0u8; CHUNK.min(len as usize).max(1)];
    loop {
        control.checkpoint().map_err(|_| CopyError::Cancelled)?;
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        output.write_all(&buf[..n])?;
        progress.add_bytes(n as u64);
    }
    output.flush()?;
    Ok(())
}

/// Removes the read-only flag so a file can be replaced or deleted.
pub fn clear_readonly(path: &Path) {
    if let Ok(meta) = path.symlink_metadata()
        && meta.permissions().readonly()
        && !meta.file_type().is_symlink()
    {
        let mut perms = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)] // intended: the file is replaced or deleted next
        perms.set_readonly(false);
        let _ = fs::set_permissions(path, perms);
    }
}
