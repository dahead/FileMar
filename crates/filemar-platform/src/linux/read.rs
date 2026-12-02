//! Reading small files that may be anything: a FIFO or device named like an icon or a desktop entry would block a
//! worker, and a huge file would fill memory, so only regular files up to a limit are read.

use std::path::Path;

/// At most `limit` bytes of the regular file `path`, opened without blocking: a named pipe or a device in an icon's
/// or a desktop entry's place (a link to `/dev/zero`) must neither stop the icon workers nor fill the memory.
pub(crate) fn read_regular(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .ok()?;
    let len = file.metadata().ok().filter(std::fs::Metadata::is_file)?.len();
    if len > limit {
        return None;
    }
    let mut data = Vec::with_capacity(len as usize);
    file.take(limit).read_to_end(&mut data).ok()?;
    Some(data)
}
