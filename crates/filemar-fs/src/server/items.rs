//! Single items on a server: rename one, create a folder or a file with the first free name. Blocking: workers only.

use super::port::RemoteHub;
use crate::path::{FileName, NameShape, RemotePath, free_name};
use std::ffi::OsStr;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

fn parse(path: &Path) -> io::Result<RemotePath> {
    RemotePath::parse(path).ok_or_else(super::bad_address)
}

/// A typed or made-up name as one path part.
fn plain(name: &str) -> io::Result<FileName> {
    FileName::new(name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("rename.invalid_characters")))
}

/// Renames the item `from` to `name` in its folder; `AlreadyExists` when that name is taken (a change of case only
/// is a rename: servers are case-sensitive).
pub fn rename(hub: &dyn RemoteHub, from: &Path, name: &str) -> io::Result<()> {
    let from = parse(from)?;
    let root = || io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("common.cannot_rename_root"));
    let to = from.parent().ok_or_else(root)?.join(&plain(name)?);
    let fs = hub.connect(&from.server)?;
    match fs.stat(&to.path) {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs.rename(&from.path, &to.path),
        Err(e) => Err(e),
    }
}

/// An item to create: an empty folder or a file with its content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewItem {
    Folder,
    File(Vec<u8>),
}

impl NewItem {
    /// The shape of the item's name: a file's extension stays when a free name is made.
    pub fn name_shape(&self) -> NameShape {
        match self {
            NewItem::Folder => NameShape::Whole,
            NewItem::File(_) => NameShape::File,
        }
    }
}

/// Creates `new` named `name`, or the first free variant ("name (2)"), in `folder`; returns its path.
pub fn create(hub: &dyn RemoteHub, folder: &Path, name: &str, new: &NewItem) -> io::Result<PathBuf> {
    let folder = parse(folder)?;
    let fs = hub.connect(&folder.server)?;
    let exists =
        |n: &OsStr| FileName::new(&n.to_string_lossy()).is_some_and(|n| fs.stat(&folder.path.join(&n)).is_ok());
    let name = free_name(OsStr::new(name), new.name_shape(), None, exists);
    let item = folder.join(&plain(&name.to_string_lossy())?);
    match new {
        NewItem::Folder => fs.make_dir(&item.path)?,
        NewItem::File(content) => {
            let mut file = fs.create(&item.path)?;
            let written = match file.write_all(content) {
                Ok(()) => file.finish(),
                Err(e) => {
                    // The upload ends before its file is removed.
                    drop(file);
                    Err(e)
                }
            };
            if let Err(e) = written {
                let _ = fs.remove_file(&item.path);
                return Err(e);
            }
        }
    }
    Ok(item.to_path())
}
