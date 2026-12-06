//! A result as it stands now, after files were deleted, moved or replaced with hard links: files that are gone
//! leave it, and a duplicate group left with fewer than two files (or with one file under several names) leaves
//! it too; its remaining files become unique (listed where the result lists unique files).

use super::result::{CompareResult, FileIx, GivenFiles, Group, Scope};
use crate::vfs::FileIdentity;

/// What is at a compared file's path now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Gone,
    /// A file is there, with its identity where it is known.
    Here(Option<FileIdentity>),
}

/// `result` without what is gone (`presence` by file index), and for each file of it its index in `result`.
pub fn current(result: &CompareResult, presence: &[Presence]) -> (CompareResult, Vec<FileIx>) {
    let here = |i: FileIx| presence.get(i.as_usize()).is_some_and(|p| *p != Presence::Gone);
    let mut out = CompareResult {
        compared: result.compared,
        errors: result.errors.clone(),
        cancelled: result.cancelled,
        ..Default::default()
    };
    let mut origin: Vec<FileIx> = Vec::with_capacity(result.files.len());
    let mut take = |out: &mut CompareResult, i: FileIx| {
        origin.push(i);
        out.files.push(result.file(i).clone());
        FileIx::from_usize(out.files.len() - 1)
    };
    let mut left_alone: Vec<FileIx> = Vec::new();
    for group in &result.groups {
        let members: Vec<FileIx> = group.files.iter().copied().filter(|&i| here(i)).collect();
        if distinct(&members, presence) >= 2 {
            let files = members.iter().map(|&i| take(&mut out, i)).collect();
            out.groups.push(Group { files, ..group.clone() });
        } else {
            left_alone.extend(members);
        }
    }
    out.scope = match &result.scope {
        Scope::Given(given) => {
            let mut unique: Vec<FileIx> = given.unique.iter().copied().filter(|&i| here(i)).chain(left_alone).collect();
            unique.sort_unstable();
            let unique = unique.iter().map(|&i| take(&mut out, i)).collect();
            let failed = given.failed.iter().map(|&i| take(&mut out, i)).collect();
            let unchanged = out.groups.len() == result.groups.len() && origin.len() == result.files.len();
            Scope::Given(GivenFiles { unique, failed, pairing: given.pairing.filter(|_| unchanged) })
        }
        Scope::Searched { unique } => Scope::Searched { unique: unique + left_alone.len() },
    };
    (out, origin)
}

/// The number of distinct files among `members` (an unknown identity counts as a file of its own).
fn distinct(members: &[FileIx], presence: &[Presence]) -> usize {
    let mut seen: Vec<FileIdentity> = Vec::with_capacity(members.len());
    let mut unknown = 0;
    for &i in members {
        match presence[i.as_usize()] {
            Presence::Here(Some(id)) if !seen.contains(&id) => seen.push(id),
            Presence::Here(None) => unknown += 1,
            _ => {}
        }
    }
    seen.len() + unknown
}
