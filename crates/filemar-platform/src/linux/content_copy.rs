//! Copying a file's content on Linux ([`ContentCopy`]): a reflink where the file system can share the blocks, else
//! `copy_file_range` (the kernel copies, no round trip through this process), else the portable loop.

use crate::unix::files::ContentCopy;
use filemar_fs::vfs::{Tick, copy_data};
use rustix::fs::XattrFlags;
use rustix::io::Errno;
use std::fs::File;
use std::io;

/// Bytes per `copy_file_range` call: the pause / cancel checkpoint and the progress step of a large file.
const RANGE_CHUNK: usize = 16 << 20;
/// The longest value an extended attribute can have (`XATTR_SIZE_MAX`).
const XATTR_SIZE_MAX: usize = 64 << 10;

pub(super) struct KernelCopy;

impl ContentCopy for KernelCopy {
    fn copy_content(&self, input: &mut File, output: &mut File, len: u64, tick: &mut Tick) -> io::Result<()> {
        // A length of 0 may be a lie (files of /proc): those are read.
        if len > 0 {
            tick(0)?;
            if rustix::fs::ioctl_ficlone(&*output, &*input).is_ok() {
                return Ok(tick(len)?);
            }
            let mut copied = false;
            loop {
                match rustix::fs::copy_file_range(&*input, None, &*output, None, RANGE_CHUNK) {
                    Ok(0) if copied => return Ok(()),
                    Ok(0) => break,
                    Ok(n) => {
                        copied = true;
                        tick(n as u64)?;
                    }
                    Err(Errno::INTR) => {}
                    // Not between these two file systems, not for this kind of file: the loop below can.
                    Err(_) if !copied => break,
                    Err(e) => return Err(io::Error::from(e)),
                }
            }
        }
        copy_data(input, output, len, tick)
    }

    /// The attributes `to` refuses (another file system, a namespace only root may write) stay behind without an
    /// error, as with `cp --preserve=xattr`.
    fn copy_attributes(&self, from: &File, to: &File) {
        let Ok(size) = rustix::fs::flistxattr_query(from) else { return };
        if size == 0 {
            return;
        }
        let mut names = vec![0u8; size];
        let Ok(len) = rustix::fs::flistxattr(from, &mut names[..]) else { return };
        let mut value = vec![0u8; XATTR_SIZE_MAX];
        for name in names[..len].split(|&b| b == 0).filter(|name| !name.is_empty()) {
            if let Ok(n) = rustix::fs::fgetxattr(from, name, &mut value[..]) {
                let _ = rustix::fs::fsetxattr(to, name, &value[..n], XattrFlags::empty());
            }
        }
    }
}
