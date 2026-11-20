//! "Replace with hard links": a duplicate becomes another name of the file kept from its group, so its bytes take
//! no room once the trash is emptied. Per file: both files must still be as they were compared (size and modified
//! time) and on one file system; a hard link to the kept file is made under a free hidden name next to the
//! duplicate, the duplicate goes to the trash and the link takes its name. Taking it back ([`unlink`], undo)
//! removes the link and restores the duplicate from the trash; doing it again ([`link`], redo) checks the same.

use crate::control::Control;
use crate::file_ops::{Files, OpError, Progress, Trash};
use crate::i18n::t;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A duplicate and the file it becomes a name of, with what both were like when they were compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkPair {
    pub duplicate: PathBuf,
    pub kept: PathBuf,
    pub size: u64,
    /// Last modified of the duplicate and of the kept file, seconds since 1970.
    pub modified: [i64; 2],
}

/// Replaces each pair's duplicate with a hard link to its kept file; returns the pairs done and the errors. A
/// duplicate that already is a name of its kept file is left as it is.
pub fn link(
    pairs: &[LinkPair],
    files: &dyn Files,
    trash: &dyn Trash,
    control: &Control,
    progress: &Progress,
) -> (Vec<LinkPair>, Vec<OpError>) {
    let mut done = Vec::new();
    let mut errors = Vec::new();
    progress.set_totals(0, pairs.len() as u64);
    for pair in pairs {
        if control.checkpoint().is_err() {
            break;
        }
        progress.set_current(&pair.duplicate);
        match link_one(pair, files, trash) {
            Ok(true) => done.push(pair.clone()),
            Ok(false) => {}
            Err(message) => errors.push(OpError { path: pair.duplicate.clone(), message }),
        }
        progress.add_items(1);
    }
    (done, errors)
}

/// Takes back [`link`]: each link that is still a name of its kept file goes, and the duplicate comes back from
/// the trash; returns the pairs taken back and (path, message) for the others.
pub fn unlink(pairs: &[LinkPair], files: &dyn Files, trash: &dyn Trash) -> (Vec<LinkPair>, Vec<(PathBuf, String)>) {
    let mut done = Vec::new();
    let mut errors = Vec::new();
    for pair in pairs.iter().rev() {
        match unlink_one(pair, files, trash) {
            Ok(()) => done.push(pair.clone()),
            Err(message) => errors.push((pair.duplicate.clone(), message)),
        }
    }
    done.reverse();
    (done, errors)
}

/// `Ok(false)`: the duplicate already is a name of the kept file.
fn link_one(pair: &LinkPair, files: &dyn Files, trash: &dyn Trash) -> Result<bool, String> {
    let as_compared = |path: &Path, modified: i64| {
        fs::symlink_metadata(path).is_ok_and(|m| {
            m.is_file() && m.len() == pair.size && crate::dir_reader::meta_from_std(&m).modified == modified
        })
    };
    if !as_compared(&pair.duplicate, pair.modified[0]) || !as_compared(&pair.kept, pair.modified[1]) {
        return Err(t("compare.changed_since").to_owned());
    }
    if same_file(files, &pair.duplicate, &pair.kept) == Some(true) {
        return Ok(false);
    }
    let (Some(dir), Some(name)) = (pair.duplicate.parent(), pair.duplicate.file_name()) else {
        return Err(t("common.not_regular_file").to_owned());
    };
    let mut hidden = std::ffi::OsString::from(".");
    hidden.push(name);
    hidden.push(".filemar-link");
    let temp = crate::naming::unique_name(dir, &hidden, false, "");
    fs::hard_link(&pair.kept, &temp).map_err(|e| describe(&e))?;
    if let Some((_, message)) = trash.trash(std::slice::from_ref(&pair.duplicate)).pop() {
        let _ = fs::remove_file(&temp);
        return Err(message);
    }
    if let Err(e) = fs::rename(&temp, &pair.duplicate) {
        // The duplicate comes back; the link goes.
        let _ = fs::remove_file(&temp);
        let _ = trash.restore(std::slice::from_ref(&pair.duplicate));
        return Err(describe(&e));
    }
    Ok(true)
}

fn unlink_one(pair: &LinkPair, files: &dyn Files, trash: &dyn Trash) -> Result<(), String> {
    // Only a name of the kept file goes (an unknown identity: a file of the kept file's size).
    let linked = match same_file(files, &pair.duplicate, &pair.kept) {
        Some(same) => same,
        None => fs::symlink_metadata(&pair.duplicate).is_ok_and(|m| m.is_file() && m.len() == pair.size),
    };
    if !linked {
        return Err(t("compare.no_longer_linked").to_owned());
    }
    fs::remove_file(&pair.duplicate).map_err(|e| describe(&e))?;
    if let Some((_, message)) = trash.restore(std::slice::from_ref(&pair.duplicate)).pop() {
        // No hole where the duplicate was: the link comes back.
        let _ = fs::hard_link(&pair.kept, &pair.duplicate);
        return Err(message);
    }
    Ok(())
}

/// Whether `a` and `b` are names of one file (`None`: unknown).
fn same_file(files: &dyn Files, a: &Path, b: &Path) -> Option<bool> {
    Some(files.identity(a)? == files.identity(b)?)
}

/// An error in plain words: a link across drives cannot be made.
fn describe(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::CrossesDevices => t("compare.link_other_drive").to_owned(),
        _ => e.to_string(),
    }
}
