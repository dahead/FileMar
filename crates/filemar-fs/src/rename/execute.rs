//! Executing renames in one folder, including swaps (A -> B, B -> A) and case-only changes: every target
//! that is also a source name first goes to a temporary name, then to its target.

use crate::path::{FileName, PathCase};
use crate::transfer::{OpCause, OpError};
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;

/// One item of a folder from its old name to a new one. Names are OS names: a name that is not valid Unicode (Linux)
/// is renamed byte for byte, never by a lossy copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    pub old: OsString,
    pub new: OsString,
}

impl Rename {
    /// The rename that undoes this one.
    pub fn reversed(&self) -> Rename {
        Rename { old: self.new.clone(), new: self.old.clone() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameResult {
    /// Renames that happened: the undo entry.
    pub done: Vec<Rename>,
    /// One per failed rename, by the item's old path.
    pub errors: Vec<OpError>,
}

/// Makes `renames` inside `folder`. Never overwrites an existing file.
pub fn execute(folder: &Path, renames: &[Rename], case: PathCase) -> RenameResult {
    let mut result = RenameResult::default();
    let is_source = |name: &OsStr| renames.iter().any(|r| case.os_eq(&r.old, name));
    let failed = |old: &OsStr, cause: OpCause| OpError::new(folder.join(old), cause);
    let failed_io = |old: &OsStr, e: io::Error| failed(old, e.into());
    // Under a temporary name until every other source has left its name.
    let mut parked: Vec<(&Rename, OsString)> = Vec::new();
    for r in renames.iter().filter(|r| r.old != r.new) {
        let Rename { old, new } = r;
        if is_source(new) {
            let temp = OsString::from(format!("~filemar-rename-{}", crate::ids::new_id::<crate::ids::Uid>()));
            match rename(folder, old, &temp) {
                Ok(()) => parked.push((r, temp)),
                Err(e) => result.errors.push(failed_io(old, e)),
            }
        } else {
            match rename(folder, old, new) {
                Ok(()) => result.done.push(r.clone()),
                Err(e) => result.errors.push(failed_io(old, e)),
            }
        }
    }
    for (r, temp) in parked {
        let Rename { old, new } = r;
        match rename(folder, &temp, new) {
            Ok(()) => result.done.push(r.clone()),
            Err(e) => {
                // Put it back under its old name if that is still free.
                if let Err(back) = rename(folder, &temp, old) {
                    let cause = OpCause::LeftAs { error: e.into(), temp, back: back.into() };
                    result.errors.push(failed(old, cause));
                } else {
                    result.errors.push(failed_io(old, e));
                }
            }
        }
    }
    result
}

fn rename(folder: &Path, from: &OsStr, to: &OsStr) -> io::Result<()> {
    let (src, dst) = (folder.join(from), folder.join(to));
    // std::fs::rename replaces existing files on Linux; refuse instead.
    if dst.symlink_metadata().is_ok() {
        // Only Unicode names differ by letter case alone.
        if let (Some(from), Some(to)) = (from.to_str(), to.to_str())
            && is_case_alias(folder, from, to)
        {
            return rename_case(folder, from, to);
        }
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, filemar_i18n::t("common.already_exists")));
    }
    std::fs::rename(&src, &dst)
}

/// `new` differs from `old` only in letter case and the folder finds `old` under it: a file system that ignores
/// case (FAT, exFAT, NTFS mounted on Linux) under a case-sensitive system. No item is named exactly `new`. Reads
/// the folder: only for a name that already seems taken.
pub(crate) fn is_case_alias(folder: &Path, old: &str, new: &str) -> bool {
    old != new
        && PathCase::Insensitive.eq(old, new)
        && std::fs::read_dir(folder)
            .is_ok_and(|mut entries| !entries.any(|e| e.is_ok_and(|e| e.file_name() == std::ffi::OsStr::new(new))))
}

/// Renames `old` to `new`, another spelling of it, through a temporary name: a file system that ignores case may
/// take a direct rename for "nothing to do". After a failed second step the item gets its old name back.
pub(crate) fn rename_case(folder: &Path, old: &str, new: &str) -> io::Result<()> {
    let temp = folder.join(format!("~filemar-rename-{}", crate::ids::new_id::<crate::ids::Uid>()));
    std::fs::rename(folder.join(old), &temp)?;
    std::fs::rename(&temp, folder.join(new)).inspect_err(|_| {
        let _ = std::fs::rename(&temp, folder.join(old));
    })
}

/// Why an inline rename failed.
#[derive(Debug)]
pub enum RenameError {
    /// An item named `new` already exists in the folder.
    Exists { new: FileName },
    /// Renaming the item `old` failed.
    Failed { old: OsString, source: io::Error },
}

impl std::fmt::Display for RenameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenameError::Exists { new } => f.write_str(&filemar_i18n::tf!("list.cannot_rename_already_exists", new)),
            RenameError::Failed { old, source } => {
                f.write_str(&filemar_i18n::tf!("list.cannot_rename", old.to_string_lossy(), source))
            }
        }
    }
}

impl std::error::Error for RenameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RenameError::Exists { .. } => None,
            RenameError::Failed { source, .. } => Some(source),
        }
    }
}

/// Renames the item `old` in `folder` to `new` (an inline rename: list, navigation pane). A name that is taken is
/// refused – unless `new` is `old` in other letter case and the folder lists no item named exactly `new`: the file
/// system ignores case then, and the item that seems to be there is `old` itself. Whether it does is the folder's
/// matter, not the system's: Windows has folders that tell case apart (WSL, `fsutil setCaseSensitiveInfo`), Linux
/// mounts FAT and NTFS that do not.
pub fn rename_one(folder: &Path, old: &OsStr, new: &FileName) -> Result<(), RenameError> {
    let (from, to) = (folder.join(old), folder.join(new.as_str()));
    let failed = |source| RenameError::Failed { old: old.to_owned(), source };
    if to.symlink_metadata().is_ok() {
        // Only Unicode names differ by letter case alone.
        let Some(old) = old.to_str().filter(|old| is_case_alias(folder, old, new.as_str())) else {
            return Err(RenameError::Exists { new: new.clone() });
        };
        return rename_case(folder, old, new.as_str()).map_err(failed);
    }
    std::fs::rename(&from, &to).map_err(failed)
}
