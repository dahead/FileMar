//! A result as it stands now, after files were deleted, moved or replaced with hard links: files that are gone
//! leave it, and a duplicate group left with fewer than two files (or with one file under several names) leaves
//! it too; its remaining files become unique (listed where the result lists unique files).

use super::result::{CompareResult, Group};
use crate::vfs::FileIdentity;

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
