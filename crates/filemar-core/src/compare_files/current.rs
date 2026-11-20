//! A result as it stands now, after files were deleted, moved or replaced with hard links: files that are gone
//! leave it, and a duplicate group left with fewer than two files (or with one file under several names) leaves
//! it too; its remaining files become unique (listed where the result lists unique files).

use super::{CompareResult, Group};
use crate::file_ops::FileIdentity;

/// What is at a compared file's path now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Gone,
    /// A file is there, with its identity where it is known.
    Here(Option<FileIdentity>),
}

/// `result` without what is gone (`presence` by file index), and for each file of it its index in `result`.
pub fn current(result: &CompareResult, presence: &[Presence]) -> (CompareResult, Vec<u32>) {
    let here = |i: u32| presence.get(i as usize).is_some_and(|p| *p != Presence::Gone);
    let mut out = CompareResult {
        compared: result.compared,
        unique_count: result.unique_count,
        lists_unique: result.lists_unique,
        errors: result.errors.clone(),
        cancelled: result.cancelled,
        ..Default::default()
    };
    let mut origin: Vec<u32> = Vec::with_capacity(result.files.len());
    let mut take = |out: &mut CompareResult, i: u32| {
        origin.push(i);
        out.files.push(result.files[i as usize].clone());
        out.files.len() as u32 - 1
    };
    let mut left_alone: Vec<u32> = Vec::new();
    for group in &result.groups {
        let members: Vec<u32> = group.files.iter().copied().filter(|&i| here(i)).collect();
        if distinct(&members, presence) >= 2 {
            let files = members.iter().map(|&i| take(&mut out, i)).collect();
            out.groups.push(Group { files, ..group.clone() });
        } else {
            left_alone.extend(members);
        }
    }
    if result.lists_unique {
        let mut unique: Vec<u32> = result.unique.iter().copied().filter(|&i| here(i)).chain(left_alone).collect();
        unique.sort_unstable();
        out.unique = unique.iter().map(|&i| take(&mut out, i)).collect();
        out.unique_count = out.unique.len();
        out.failed = result.failed.iter().map(|&i| take(&mut out, i)).collect();
    } else {
        out.unique_count += left_alone.len();
    }
    let unchanged = out.groups.len() == result.groups.len() && origin.len() == result.files.len();
    out.pairing = result.pairing.filter(|_| unchanged);
    (out, origin)
}

/// The number of distinct files among `members` (an unknown identity counts as a file of its own).
fn distinct(members: &[u32], presence: &[Presence]) -> usize {
    let mut seen: Vec<FileIdentity> = Vec::with_capacity(members.len());
    let mut unknown = 0;
    for &i in members {
        match presence[i as usize] {
            Presence::Here(Some(id)) if !seen.contains(&id) => seen.push(id),
            Presence::Here(None) => unknown += 1,
            _ => {}
        }
    }
    seen.len() + unknown
}

#[cfg(test)]
mod tests {
    use super::super::{File, Pairing};
    use super::*;

    fn file(name: &str) -> File {
        File { path: name.into(), size: 1, modified: 0, hash: None }
    }

    fn result(lists_unique: bool) -> CompareResult {
        let group = |files: Vec<u32>| Group { hash: [files[0] as u8; 32], size: 1, files };
        CompareResult {
            files: ["a1", "a2", "a3", "b1", "b2", "u"].map(file).to_vec(),
            groups: vec![group(vec![0, 1, 2]), group(vec![3, 4])],
            unique: if lists_unique { vec![5] } else { Vec::new() },
            compared: 6,
            unique_count: 1,
            lists_unique,
            pairing: Some(Pairing::Identical),
            ..Default::default()
        }
    }

    fn ids(n: u64) -> Vec<Presence> {
        (0..n).map(|i| Presence::Here(Some((1, i as u128)))).collect()
    }

    fn names(r: &CompareResult, files: &[u32]) -> Vec<String> {
        files.iter().map(|&i| r.files[i as usize].path.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn nothing_gone_keeps_the_result() {
        let r = result(true);
        let (now, origin) = current(&r, &ids(6));
        assert_eq!((now.groups.len(), now.unique.len()), (2, 1));
        assert_eq!(origin, [0, 1, 2, 3, 4, 5]);
        assert_eq!(now.pairing, Some(Pairing::Identical));
    }

    #[test]
    fn gone_files_leave_and_a_group_of_one_dissolves_into_unique() {
        let r = result(true);
        let mut presence = ids(6);
        presence[1] = Presence::Gone;
        presence[4] = Presence::Gone;
        let (now, origin) = current(&r, &presence);
        assert_eq!(now.groups.len(), 1);
        assert_eq!(names(&now, &now.groups[0].files), ["a1", "a3"]);
        assert_eq!(names(&now, &now.unique), ["b1", "u"]);
        assert_eq!(now.unique_count, 2);
        assert_eq!(origin, [0, 2, 3, 5]);
        assert_eq!(now.pairing, None);
    }

    #[test]
    fn names_of_one_file_are_no_duplicates_and_unlisted_unique_files_are_counted() {
        let r = result(false);
        let mut presence = ids(6);
        // b2 is now a hard link to b1.
        presence[4] = presence[3];
        let (now, _) = current(&r, &presence);
        assert_eq!(now.groups.len(), 1);
        assert!(now.unique.is_empty());
        assert_eq!(now.unique_count, 3);
        assert_eq!(now.files.len(), 3);
    }

    #[test]
    fn unknown_identities_count_as_files_of_their_own() {
        let r = result(false);
        let (now, _) = current(&r, &[Presence::Here(None); 6]);
        assert_eq!(now.groups.len(), 2);
    }
}
