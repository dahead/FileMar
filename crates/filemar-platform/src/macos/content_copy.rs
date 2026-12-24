//! Copying a file's content on macOS ([`ContentCopy`]): the portable loop, which reports its progress. What hangs on
//! the file (extended attributes with the resource fork and the Finder's tags, access control lists) goes through the
//! system's `fcopyfile`.

use crate::unix::files::ContentCopy;
use filemar_fs::vfs::{Tick, copy_data};
use rustix::fs::{CopyfileFlags, copyfile_state_alloc, copyfile_state_free, fcopyfile};
use std::fs::File;
use std::io;

pub(super) struct CopyfileCopy;

impl ContentCopy for CopyfileCopy {
    fn copy_content(&self, input: &mut File, output: &mut File, len: u64, tick: &mut Tick) -> io::Result<()> {
        copy_data(input, output, len, tick)
    }

    /// What `to` refuses (another file system) stays behind without an error.
    fn copy_attributes(&self, from: &File, to: &File) {
        let Ok(state) = copyfile_state_alloc() else { return };
        // SAFETY: `state` was allocated above and is freed once, after its only use.
        unsafe {
            let _ = fcopyfile(from, to, state, CopyfileFlags::XATTR | CopyfileFlags::ACL);
            let _ = copyfile_state_free(state);
        }
    }
}
