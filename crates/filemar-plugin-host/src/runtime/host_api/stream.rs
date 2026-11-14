//! API 0.9: reading a file's contents for a plugin (`read`) – a real file straight from the disk, an entry of a
//! virtual file system through filemar, which asks the entry's plugin.

use super::{HostContext, context, required, status};
use crate::protocol::{LogLevel, Query, Reply};
use filemar_plugin_api::abi::{FmBytesSink, FmStatus, FmStr, STREAM_CHUNK_MAX};
use std::ffi::c_void;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::path::Path;

/// Up to `length` bytes of the real file `path` from `offset`, and whether the file ends with them.
fn read_file(path: &Path, offset: u64, length: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut file = std::fs::File::open(path)?;
    if offset > 0 {
        file.seek(SeekFrom::Start(offset))?;
    }
    let mut bytes = Vec::new();
    file.take(length as u64).read_to_end(&mut bytes)?;
    let end = bytes.len() < length;
    Ok((bytes, end))
}

/// The bytes of an entry of a virtual file system, asked from filemar, for the plugin's job `job` (0: none):
/// `CANCELLED` once filemar cancelled that job.
fn read_entry(
    ctx: &HostContext,
    job: u64,
    path: &str,
    offset: u64,
    length: usize,
) -> Result<(Vec<u8>, bool), FmStatus> {
    let cancelled = || ctx.shared.job_cancelled(job);
    if cancelled() {
        return Err(FmStatus::CANCELLED);
    }
    let request = Query::Read { path: path.to_owned(), offset, length: length as u64 };
    match ctx.query_unless(request, &cancelled) {
        None if cancelled() => Err(FmStatus::CANCELLED),
        Some(Reply::Bytes { bytes, end }) => Ok((bytes.0, end)),
        Some(Reply::Status(code, _)) if code != 0 => Err(FmStatus(code)),
        Some(Reply::Failed(why)) => {
            ctx.log(LogLevel::Error, format!("read: {why}"));
            Err(FmStatus::FAILED)
        }
        _ => Err(FmStatus::FAILED),
    }
}

pub(super) unsafe extern "C" fn read(
    host: *mut c_void,
    job: u64,
    path: FmStr,
    offset: u64,
    length: u64,
    user: *mut c_void,
    sink: FmBytesSink,
) -> FmStatus {
    // SAFETY: our pointer, a borrowed string and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), required(path)?);
            let length = usize::try_from(length).unwrap_or(usize::MAX).min(STREAM_CHUNK_MAX);
            let (bytes, end) = match filemar_core::virtual_folder::vfs_level(Path::new(path)) {
                // filemar would ask this plugin while its thread waits here: nobody could answer.
                Some(level) if level.plugin == ctx.id && ctx.on_plugin_thread() => {
                    return Err(FmStatus::DEADLOCK);
                }
                Some(_) => read_entry(ctx, job, path, offset, length)?,
                None if !Path::new(path).is_absolute() => return Err(FmStatus::INVALID_ARGUMENT),
                None => {
                    let _hosted = ctx.hosted();
                    read_file(Path::new(path), offset, length)
                }
                .map_err(|e| {
                    if e.kind() == io::ErrorKind::NotFound {
                        return FmStatus::NOT_FOUND;
                    }
                    ctx.log(LogLevel::Error, format!("read {path}: {e}"));
                    FmStatus::FAILED
                })?,
            };
            sink(user, bytes.as_ptr(), bytes.len(), u32::from(end));
            Ok(())
        })()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_file_is_read_in_chunks_up_to_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.bin");
        std::fs::write(&path, b"0123456789").unwrap();
        assert_eq!(read_file(&path, 0, 4).unwrap(), (b"0123".to_vec(), false));
        assert_eq!(read_file(&path, 4, 6).unwrap(), (b"456789".to_vec(), false));
        assert_eq!(read_file(&path, 8, 6).unwrap(), (b"89".to_vec(), true));
        assert_eq!(read_file(&path, 10, 6).unwrap(), (Vec::new(), true));
        assert_eq!(read_file(&path, 99, 6).unwrap(), (Vec::new(), true));
        assert_eq!(read_file(&dir.path().join("none"), 0, 1).unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
