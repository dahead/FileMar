//! Single items on a server: rename one, create a folder or a file with the first free name. Blocking: workers only.

use super::port::RemoteHub;
use crate::path::RemotePath;
use crate::path::{NameShape, free_name};
use std::ffi::OsStr;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

fn parse(path: &Path) -> io::Result<RemotePath> {
    RemotePath::parse(path).ok_or_else(super::bad_address)
}

/// Renames the item `from` to `name` in its folder; `AlreadyExists` when that name is taken (a change of case only
/// is a rename: servers are case-sensitive).
pub fn rename(hub: &dyn RemoteHub, from: &Path, name: &str) -> io::Result<()> {
    let from = parse(from)?;
    let root = || io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("common.cannot_rename_root"));
    let to = from.parent().ok_or_else(root)?.join(name);
    let fs = hub.connect(&from.server)?;
    match fs.stat(&to.path) {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs.rename(&from.path, &to.path),
        Err(e) => Err(e),
    }
}

/// Creates a folder (or a file with `content`) named `name`, or the first free variant ("name (2)"), in `folder`;
/// returns its path.
pub fn create(hub: &dyn RemoteHub, folder: &Path, name: &str, is_folder: bool, content: &[u8]) -> io::Result<PathBuf> {
    let folder = parse(folder)?;
    let fs = hub.connect(&folder.server)?;
    let exists = |n: &OsStr| fs.stat(&folder.join(&n.to_string_lossy()).path).is_ok();
    let shape = if is_folder { NameShape::Whole } else { NameShape::File };
    let name = free_name(OsStr::new(name), shape, None, exists);
    let item = folder.join(&name.to_string_lossy());
    if is_folder {
        fs.make_dir(&item.path)?;
    } else {
        let mut file = fs.create(&item.path)?;
        let written = file.write_all(content).and_then(|()| file.finish());
        if let Err(e) = written {
            let _ = fs.remove_file(&item.path);
            return Err(e);
        }
    }
    Ok(item.to_path())
}
