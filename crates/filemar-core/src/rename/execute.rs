//! Executing renames in one folder, including swaps (A -> B, B -> A) and case-only changes: every target
//! that is also a source name first goes to a temporary name, then to its target.

use crate::paths::PathCase;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameResult {
    /// Renames that happened (old, new): the undo entry.
    pub done: Vec<(String, String)>,
    /// (name, message) per failed rename.
    pub errors: Vec<(String, String)>,
}

/// Renames `pairs` (old name, new name) inside `folder`. Never overwrites an existing file.
pub fn execute(folder: &Path, pairs: &[(String, String)], case: PathCase) -> RenameResult {
    let mut result = RenameResult::default();
    let is_source = |name: &str| pairs.iter().any(|(old, _)| case.eq(old, name));
    let mut parked: Vec<(String, String, String)> = Vec::new(); // (old, temp, new)
    for (old, new) in pairs.iter().filter(|(old, new)| old != new) {
        if is_source(new) {
            let temp = format!("~filemar-rename-{}", crate::ids::new_id());
            match rename(folder, old, &temp) {
                Ok(()) => parked.push((old.clone(), temp, new.clone())),
                Err(e) => result.errors.push((old.clone(), e)),
            }
        } else {
            match rename(folder, old, new) {
                Ok(()) => result.done.push((old.clone(), new.clone())),
                Err(e) => result.errors.push((old.clone(), e)),
            }
        }
    }
    for (old, temp, new) in parked {
        match rename(folder, &temp, &new) {
            Ok(()) => result.done.push((old, new)),
            Err(e) => {
                // Put it back under its old name if that is still free.
                if let Err(back) = rename(folder, &temp, &old) {
                    result.errors.push((old.clone(), crate::tf!("{}; left as {}: {}", e, temp, back)));
                } else {
                    result.errors.push((old, e));
                }
            }
        }
    }
    result
}

fn rename(folder: &Path, from: &str, to: &str) -> Result<(), String> {
    let (src, dst) = (folder.join(from), folder.join(to));
    // std::fs::rename replaces existing files on Linux; refuse instead.
    if dst.symlink_metadata().is_ok() {
        return Err(crate::i18n::t("Already exists").into());
    }
    std::fs::rename(&src, &dst).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn swaps_and_plain_renames() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("a.txt"), "A").unwrap();
        fs::write(d.join("b.txt"), "B").unwrap();
        fs::write(d.join("c.txt"), "C").unwrap();
        let r =
            execute(d, &[pair("a.txt", "b.txt"), pair("b.txt", "a.txt"), pair("c.txt", "d.txt")], PathCase::Sensitive);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(fs::read_to_string(d.join("b.txt")).unwrap(), "A");
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "B");
        assert_eq!(fs::read_to_string(d.join("d.txt")).unwrap(), "C");
        assert_eq!(r.done.len(), 3);
        // Undo: reversed pairs.
        let undo: Vec<_> = r.done.iter().map(|(o, n)| (n.clone(), o.clone())).collect();
        assert!(execute(d, &undo, PathCase::Sensitive).errors.is_empty());
        assert_eq!(fs::read_to_string(d.join("c.txt")).unwrap(), "C");
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "A");
    }

    #[test]
    fn case_only_change_and_no_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("photo.JPG"), "1").unwrap();
        fs::write(d.join("x"), "x").unwrap();
        fs::write(d.join("taken"), "t").unwrap();
        let r = execute(d, &[pair("photo.JPG", "photo.jpg"), pair("x", "taken")], PathCase::Insensitive);
        assert_eq!(r.done, [pair("photo.JPG", "photo.jpg")]);
        assert_eq!(r.errors, [("x".to_owned(), "Already exists".to_owned())]);
        assert_eq!(fs::read_to_string(d.join("taken")).unwrap(), "t");
        let names: Vec<_> = fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(names.iter().any(|n| n == "photo.jpg"));
    }
}
