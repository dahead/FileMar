//! Where the items filemar moved to the trash came from ([`Origins`]), kept in a file of filemar's own, as macOS tells
//! other programs than the Finder nothing about it. Several filemar processes share the file under a lock.

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read as _, Seek as _, Write as _};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

const FILE: &str = "trash-origins";
/// Ends every field in the file: the one byte no path has in it.
const END: u8 = 0;

/// A trashed item and where it was.
pub(super) struct Origin {
    /// Where it lies in the trash.
    pub(super) content: PathBuf,
    pub(super) original: PathBuf,
    /// The number of its file on the volume, which tells it from a later item of the same name in the trash.
    inode: u64,
}

impl Origin {
    /// The item now at `content` that was at `original`; `None` when it is gone already.
    pub(super) fn of(content: PathBuf, original: PathBuf) -> Option<Origin> {
        let inode = inode(&content)?;
        Some(Origin { content, original, inode })
    }

    /// The item is still where it was put.
    fn holds(&self) -> bool {
        inode(&self.content) == Some(self.inode)
    }

    fn write(&self, out: &mut Vec<u8>) {
        let inode = self.inode.to_string();
        for field in [self.content.as_os_str().as_bytes(), self.original.as_os_str().as_bytes(), inode.as_bytes()] {
            out.extend_from_slice(field);
            out.push(END);
        }
    }

    fn read(fields: &[&[u8]; 3]) -> Option<Origin> {
        let [content, original, inode] = fields;
        let path = |bytes| PathBuf::from(OsStr::from_bytes(bytes));
        let inode = std::str::from_utf8(inode).ok()?.parse().ok()?;
        Some(Origin { content: path(content), original: path(original), inode })
    }
}

fn inode(path: &Path) -> Option<u64> {
    Some(path.symlink_metadata().ok()?.ino())
}

/// The file with the origins, oldest first.
pub(super) struct Origins(PathBuf);

impl Origins {
    pub(super) fn current() -> Origins {
        Origins(filemar_core::store::local_data_dir().join(FILE))
    }

    /// The origins of the items that are still in the trash; none when the file cannot be read.
    pub(super) fn read(&self) -> Vec<Origin> {
        let open = || {
            let mut file = File::open(&self.0)?;
            file.lock_shared()?;
            read(&mut file)
        };
        open().unwrap_or_default()
    }

    /// Adds `new` and forgets the items that left the trash.
    pub(super) fn add(&self, new: Vec<Origin>) -> io::Result<()> {
        if new.is_empty() {
            return Ok(());
        }
        if let Some(folder) = self.0.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&self.0)?;
        file.lock()?;
        let mut bytes = Vec::new();
        read(&mut file)?.iter().chain(&new).for_each(|origin| origin.write(&mut bytes));
        file.rewind()?;
        file.set_len(0)?;
        file.write_all(&bytes)
    }
}

fn read(file: &mut File) -> io::Result<Vec<Origin>> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let fields: Vec<&[u8]> = bytes.split(|&byte| byte == END).collect();
    Ok(fields.as_chunks().0.iter().filter_map(Origin::read).filter(Origin::holds).collect())
}
